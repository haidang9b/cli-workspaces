//! Commands of the Config sync dialog: compare the shared files with each
//! CLI's own, write what was shown, and make the shared files. All of it is
//! `cli_workspaces::sync`, the same as for `cliws sync`; this file only runs it
//! off the main thread. Nothing here runs until the user opens the dialog.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use cli_workspaces::sync::{self, Comparison, Outcome, Plan};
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
    fn latest(&self) -> MutexGuard<'_, Latest> {
        // A panic while holding the lock leaves the plan itself intact.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The id of a comparison that is about to be made. From now on it's the
    /// latest one, also when an earlier one takes longer.
    fn begin(&self) -> u64 {
        let mut latest = self.latest();
        latest.id += 1;
        latest.plan = None;
        latest.id
    }

    fn keep(&self, id: u64, plan: Option<Plan>) {
        let mut latest = self.latest();
        if latest.id == id {
            latest.plan = plan.map(Arc::new);
        }
    }

    fn get(&self, id: u64) -> Option<Arc<Plan>> {
        let latest = self.latest();
        latest.plan.clone().filter(|_| latest.id == id)
    }
}

#[derive(Serialize)]
pub struct Compared {
    /// For [`sync_apply`].
    id: u64,
    /// `None`: there are no shared files yet.
    comparison: Option<Comparison>,
}

/// What each CLI would get, or a profile's in its own config dir. Writes nothing.
#[tauri::command]
pub async fn sync_compare(
    desk: State<'_, Desktop>,
    shown: State<'_, Shown>,
    profile: Option<String>,
) -> Reply<Compared> {
    let id = shown.begin();
    let paths = desk.paths.clone();
    let plan = off_main(move || Ok(sync::plan(&paths, &sync::options(profile))?)).await?;
    let comparison = plan.as_ref().map(sync::comparison);
    shown.keep(id, plan);
    Ok(Compared { id, comparison })
}

/// Write the comparison `id`, as far as it's still the same.
#[tauri::command]
pub async fn sync_apply(
    desk: State<'_, Desktop>,
    shown: State<'_, Shown>,
    id: u64,
) -> Reply<Outcome> {
    let plan = shown.get(id);
    let plan = plan.ok_or("this comparison isn't the latest one anymore")?;
    let paths = desk.paths.clone();
    let applied = off_main(move || Ok(sync::apply_shown(&paths, &plan)?)).await?;
    Ok(Outcome::from(&applied))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_answer_never_takes_the_place_of_a_newer_one() {
        let shown = Shown::default();
        let (slow, quick) = (shown.begin(), shown.begin());
        shown.keep(quick, Some(Plan::default()));
        shown.keep(slow, Some(Plan::default()));
        assert!(shown.get(quick).is_some());
        assert!(shown.get(slow).is_none());
        // Asking again makes the one before it old at once.
        shown.begin();
        assert!(shown.get(quick).is_none());
    }
}
