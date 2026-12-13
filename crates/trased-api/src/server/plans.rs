//! The plans, and the check that keeps an account inside its plan.

use sqlx::PgPool;

use crate::browser::Browser;
use crate::db;

pub struct Plan {
    pub id: &'static str,
    pub name: &'static str,
    /// US dollars a month.
    pub price: u32,
    /// Browser minutes included each month.
    pub minutes: i64,
    /// Browsers that can be open at once.
    pub browsers: usize,
}

pub const FREE: Plan = Plan { id: "free", name: "Free", price: 0, minutes: 100, browsers: 1 };
pub const STARTER: Plan = Plan { id: "starter", name: "Starter", price: 19, minutes: 100 * 60, browsers: 2 };
pub const PRO: Plan = Plan { id: "pro", name: "Pro", price: 79, minutes: 500 * 60, browsers: 5 };
pub const ALL: [&Plan; 3] = [&FREE, &STARTER, &PRO];

pub fn get(id: &str) -> &'static Plan {
    ALL.iter().copied().find(|p| p.id == id).unwrap_or(&FREE)
}

/// Why a session can't be opened right now.
pub enum Over {
    /// Every browser the plan allows is in use.
    Browsers(&'static Plan),
    /// The month's minutes are used up.
    Minutes(&'static Plan),
}

impl Over {
    pub fn message(&self) -> String {
        match self {
            Over::Browsers(p) if p.browsers == 1 => format!("The {} plan runs one browser at a time. Close the session you have open, or upgrade for more.", p.name),
            Over::Browsers(p) => format!("The {} plan runs {} browsers at a time and they are all in use. Close one, or upgrade for more.", p.name, p.browsers),
            Over::Minutes(p) => format!("You've used this month's {} browser minutes on the {} plan. Upgrade to keep going, or wait for next month.", p.minutes, p.name),
        }
    }
}

/// Checks that the owner of `key_id` may open one more session. Returns the
/// owner, to be recorded on the session. A key with no owner (made with the
/// CLI) has no limits.
pub async fn admit(db: &PgPool, browser: &Browser, key_id: &str) -> anyhow::Result<Result<Option<String>, Over>> {
    let Some(user_id) = db::api_keys::owner(db, key_id).await? else { return Ok(Ok(None)) };
    let plan = db::users::get(db, &user_id).await?.map(|u| get(&u.plan)).unwrap_or(&FREE);
    if browser.sessions.open_for(&user_id).await >= plan.browsers {
        return Ok(Err(Over::Browsers(plan)));
    }
    if db::browser_sessions::seconds_this_month(db, &user_id).await? >= plan.minutes * 60 {
        return Ok(Err(Over::Minutes(plan)));
    }
    Ok(Ok(Some(user_id)))
}
