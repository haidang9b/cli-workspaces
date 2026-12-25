//! Commands of the Config sync dialog: compare the shared files with each
//! CLI's own, write what was shown, and make the shared files. All of it is
//! `cli_workspaces::sync`, the same as for `cliws sync`; this file only runs it
//! off the main thread. Nothing here runs until the user opens the dialog.

use std::sync::{Arc, Mutex, PoisonError};

use cli_workspaces::sync::{self, Outcome, Page, Plan};
use serde::Serialize;
use tauri::State;

use crate::api::{Desktop, Reply};
use crate::saved::off_main;

/// The comparison that is on screen. Apply writes this one and no other.
#[derive(Default)]
pub struct Shown(Mutex<Latest>);

#[derive(Default)]
struct Latest {
    id: u64,
    plan: Option<Arc<Plan>>,
}

impl Shown {
    /// Keep `plan`, and give what the page gets to see of it.
    fn show(&self, plan: Option<Plan>) -> Comparison {
        // A panic while holding the lock leaves the plan itself intact.
        let mut latest = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        latest.id += 1;
        latest.plan = plan.map(Arc::new);
        Comparison {
            id: latest.id,
            page: latest.plan.as_deref().map(sync::page),
        }
    }

    fn get(&self, id: u64) -> Option<Arc<Plan>> {
        let latest = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        latest.plan.clone().filter(|_| latest.id == id)
    }
}

#[derive(Serialize)]
pub struct Comparison {
    /// For [`sync_apply`].
    id: u64,
    /// `None`: there are no shared files yet.
    page: Option<Page>,
}

/// What each CLI would get, or a profile's in its own config dir. Writes nothing.
#[tauri::command]
pub async fn sync_compare(
    desk: State<'_, Desktop>,
    shown: State<'_, Shown>,
    profile: Option<String>,
) -> Reply<Comparison> {
    let paths = desk.paths.clone();
    let plan = off_main(move || Ok(sync::plan(&paths, &sync::options(profile))?)).await?;
    Ok(shown.show(plan))
}

#[derive(Serialize)]
pub struct Done {
    outcome: Outcome,
    /// What there is to do now.
    now: Comparison,
}

/// Write the comparison `id`, as far as it's still the same.
#[tauri::command]
pub async fn sync_apply(desk: State<'_, Desktop>, shown: State<'_, Shown>, id: u64) -> Reply<Done> {
    let plan = shown.get(id);
    let plan = plan.ok_or("this comparison isn't the latest one anymore")?;
    let paths = desk.paths.clone();
    let (applied, next) = off_main(move || Ok(sync::apply_shown(&paths, &plan)?)).await?;
    Ok(Done {
        outcome: Outcome::from(&applied),
        now: shown.show(next),
    })
}

/// Make the shared files that aren't there yet. Resolves to their directory.
#[tauri::command]
pub async fn sync_shared_files(desk: State<'_, Desktop>) -> Reply<String> {
    let paths = desk.paths.clone();
    off_main(move || {
        sync::init(&paths)?;
        Ok(paths.shared_dir().display().to_string())
    })
    .await
}
