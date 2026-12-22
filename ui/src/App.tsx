import mascot from './assets/mascot.png';

export function App() {
  return (
    <main className="start">
      <img src={mascot} alt="" width={192} />
      <h1>Big Pace</h1>
      <p>
        The screens are being built. For now, use the <code>bigpace</code> command.
      </p>
    </main>
  );
}
