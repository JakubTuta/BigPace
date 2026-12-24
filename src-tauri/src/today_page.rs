//! The Today page: what waits for the person, asked of GitHub for all of it at once.

use bigpace_engine::today::{self, Ask, Today};
use bigpace_engine::{github, worker};

use crate::{open_store, said};

#[tauri::command(async)]
pub fn read_today() -> Result<Today, String> {
    said(open_store().and_then(|store| {
        let ask = Ask {
            pulls: &github::my_open_pulls,
            reviews: &github::review_requests,
            issues: &github::assigned_issues,
        };
        today::today(&store, worker::now(), &ask)
    }))
}
