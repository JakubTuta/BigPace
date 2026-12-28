#!/usr/local/bin/node
// Installed as `browse`. Uses a web page the way a person would: an agent's script clicks,
// types and takes pictures. It runs inside the command sandbox, where nothing but this machine
// can be reached.
//   browse <address> [--serve '<command>'] [--size 1280x800] <<'JS'
//   await page.getByRole('link', { name: 'Talks' }).click();
//   await picture('talks');
//   JS
// The script has Playwright's `page`, already on the address, and `picture(name)`.
// --serve starts the app first and stops it afterwards: each command of an agent has a network of
// its own, so a server must run in the same one as the browser.
'use strict';
const fs = require('node:fs');
const http = require('node:http');
const https = require('node:https');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { pathToFileURL } = require('node:url');

const browserPath = '/opt/bigpace-browser/chrome-headless-shell';
const usage =
  "usage: browse <address or html file> [--serve '<command>'] [--size 1280x800] <<'JS'\n" +
  "await picture('name')\nJS";
// a build can be part of starting the app
const SERVER_LIMIT_MS = 10 * 60 * 1000;

function fail(message, code) {
  process.stderr.write(`browse: ${message}\n`);
  process.exit(code);
}

function arguments_(given) {
  const found = { address: null, serve: null, size: '1280x800' };
  for (let at = 0; at < given.length; at += 1) {
    const one = given[at];
    if (one === '--serve' || one === '--size') {
      at += 1;
      if (at >= given.length) fail(usage, 64);
      found[one.slice(2)] = given[at];
    } else if (one.startsWith('-') || found.address) {
      fail(usage, 64);
    } else {
      found.address = one;
    }
  }
  const size = /^(\d{2,4})x(\d{2,4})$/.exec(found.size);
  if (!found.address || !size) fail(usage, 64);
  found.viewport = { width: Number(size[1]), height: Number(size[2]) };
  if (!found.address.includes('://')) {
    found.address = pathToFileURL(path.resolve(found.address)).href;
  }
  return found;
}

/** Whether anything answers there, whatever it says. */
function answers(address) {
  return new Promise((done) => {
    const get = address.startsWith('https:') ? https.get : http.get;
    const request = get(address, { rejectUnauthorized: false, timeout: 2000 }, (answer) => {
      answer.resume();
      done(true);
    });
    request.on('timeout', () => request.destroy());
    request.on('error', () => done(false));
  });
}

async function main() {
  const { address, serve, viewport } = arguments_(process.argv.slice(2));
  if (!fs.existsSync(browserPath)) fail('there is no browser in this sandbox', 69);
  const { chromium } = require('/opt/bigpace-playwright');
  const script = process.stdin.isTTY ? '' : fs.readFileSync(0, 'utf8');

  // in the task folder, where the agent's file tools can read it; git never sees what is in it
  const out = path.resolve('.bigpace-screenshots');
  fs.mkdirSync(out, { recursive: true });
  fs.writeFileSync(path.join(out, '.gitignore'), '*\n');
  fs.mkdirSync(os.tmpdir(), { recursive: true });
  const own = fs.mkdtempSync(path.join(os.tmpdir(), 'browse.'));

  let server = null;
  let browser = null;
  // all that the server started ends with it
  const stop = () => {
    try {
      if (server) process.kill(-server.pid, 'SIGTERM');
    } catch {
      // it has ended by itself
    }
    server = null;
  };
  for (const signal of ['SIGINT', 'SIGTERM', 'SIGHUP']) {
    process.on(signal, () => {
      stop();
      process.exit(130);
    });
  }

  let code = 0;
  const errors = [];
  try {
    if (serve) {
      const log = fs.openSync(path.join(out, 'server.log'), 'w');
      server = spawn('bash', ['-c', serve], { detached: true, stdio: ['ignore', log, log] });
      let ended = false;
      server.on('exit', () => (ended = true));
      const until = Date.now() + SERVER_LIMIT_MS;
      while (!(await answers(address))) {
        if (ended || Date.now() > until) {
          const said = fs.readFileSync(path.join(out, 'server.log'), 'utf8').split('\n');
          throw new Error(
            `nothing answered at ${address}. The server said:\n${said.slice(-30).join('\n')}`,
          );
        }
        await new Promise((done) => setTimeout(done, 500));
      }
    }

    browser = await chromium.launch({
      executablePath: browserPath,
      // the browser's own sandbox needs what the sandbox around it doesn't give
      chromiumSandbox: false,
      args: ['--disable-gpu', '--disable-dev-shm-usage', '--no-proxy-server'],
      env: { ...process.env, HOME: own },
    });
    const page = await browser.newPage({ viewport });
    page.setDefaultTimeout(15000);
    page.on('console', (said) => said.type() === 'error' && errors.push(said.text()));
    page.on('pageerror', (error) => errors.push(String(error)));

    const picture = async (name, options = {}) => {
      const plain = String(name).replace(/\.png$/, '');
      if (!/^[A-Za-z0-9][A-Za-z0-9._-]{0,79}$/.test(plain)) {
        throw new Error('a picture name has letters, digits, dots and dashes');
      }
      // let what is loading or fading in arrive
      await page.waitForLoadState('networkidle', { timeout: 5000 }).catch(() => {});
      await page.waitForTimeout(700);
      const file = path.join(out, `${plain}.png`);
      fs.rmSync(file, { force: true });
      await page.screenshot({ animations: 'disabled', ...options, path: file });
      console.log(`saved .bigpace-screenshots/${plain}.png; open it with the Read tool`);
    };

    await page.goto(address);
    const AsyncFunction = Object.getPrototypeOf(async () => {}).constructor;
    try {
      if (script.trim()) await new AsyncFunction('page', 'picture', script)(page, picture);
      else await picture('page');
    } catch (error) {
      // where it got to is often what explains it
      await picture('failed').catch(() => {});
      throw error;
    }
  } catch (error) {
    process.stderr.write(`browse: ${error.message}\n`);
    code = 1;
  } finally {
    if (errors.length) {
      console.log(`the page reported:\n${errors.slice(0, 10).join('\n').slice(0, 2000)}`);
    }
    await browser?.close().catch(() => {});
    stop();
    fs.rmSync(own, { recursive: true, force: true });
  }
  process.exit(code);
}

main().catch((error) => fail(error.message, 1));
