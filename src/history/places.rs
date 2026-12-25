//! Where a tool's saved sessions are looked for: the config dir it uses
//! anyway, and those of its profiles. Each comes with how the tool is started
//! to use it, so that resuming never ends up with another account.

use std::path::{Path, PathBuf};

use crate::adapters::{Adapter, ToolId};
use crate::config::{Config, Profile};
use crate::launcher::Launch;
use crate::paths::{Paths, comparable};

/// A way to start a tool that makes it use a certain config dir.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    /// The profile and its name, or `None` for the tool without one.
    pub profile: Option<(String, Profile)>,
    /// What the tool's config-dir variable has to say, wherever it starts.
    /// `None` when nobody sets it.
    pub config_dir: Option<PathBuf>,
}

impl Start {
    /// `claude`, or `claude:work` with the profile `work`.
    pub fn label(&self, tool: ToolId) -> String {
        let profile = self.profile.as_ref().map(|(name, _)| name.clone());
        Launch::Tool { tool, profile }.label()
    }
}

/// One config dir, with every way to start the tool that uses it.
pub(super) struct Place {
    pub dir: PathBuf,
    pub starts: Vec<Start>,
}

/// The config dirs of a tool, each once.
pub(super) fn places(paths: &Paths, config: &Config, adapter: &dyn Adapter) -> Vec<Place> {
    let mut places = vec![usual(paths, adapter)];
    for (name, profile) in &config.profiles {
        if profile.tool != adapter.id() {
            continue;
        }
        let Some(dir) = profile.own_tool_dir() else {
            continue; // it uses the usual one, as without a profile
        };
        // A relative one is another directory each time: take the one that
        // `cliws run` would give it from here.
        let started_in = profile.cwd.as_deref().unwrap_or(Path::new(""));
        let dir = paths.cwd.join(started_in).join(dir);
        let start = Start {
            profile: Some((name.clone(), profile.clone())),
            config_dir: Some(dir.clone()),
        };
        let same = |place: &&mut Place| comparable(&place.dir) == comparable(&dir);
        match places.iter_mut().find(same) {
            Some(place) => place.starts.push(start),
            None => places.push(Place {
                dir,
                starts: vec![start],
            }),
        }
    }
    places
}

/// The one it uses when it's started without a profile.
fn usual(paths: &Paths, adapter: &dyn Adapter) -> Place {
    let own = paths
        .tool_dirs
        .iter()
        .find(|(tool, _)| *tool == adapter.id())
        .map(|(_, dir)| dir.clone());
    Place {
        dir: own
            .clone()
            .unwrap_or_else(|| paths.in_home(adapter.config_dir_name())),
        starts: vec![Start {
            profile: None,
            config_dir: own,
        }],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters;
    use crate::history::{SavedSession, list};
    use crate::launcher::resume_plan;

    /// A temp home with saved sessions and profiles.
    struct Home {
        tmp: tempfile::TempDir,
        paths: Paths,
        config: Config,
    }

    impl Home {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let paths = Paths::under(tmp.path());
            Self {
                tmp,
                paths,
                config: Config::default(),
            }
        }

        fn path(&self, relative: &str) -> PathBuf {
            self.tmp.path().join(relative)
        }

        /// Save the session `id` in a config dir of Claude Code.
        fn save(&self, config_dir: &Path, id: &str) {
            let project = config_dir.join("projects/-code-api");
            std::fs::create_dir_all(&project).unwrap();
            // All of the same age, so that they are listed by id.
            let line =
                r#"{"type":"user","message":{"content":"hi"},"timestamp":"2026-03-01T10:00:00Z"}"#;
            std::fs::write(project.join(format!("{id}.jsonl")), line).unwrap();
        }

        fn profile(&mut self, name: &str, profile: Profile) {
            self.config.profiles.insert(name.to_owned(), profile);
            let text = toml::to_string(&self.config).unwrap();
            std::fs::create_dir_all(&self.paths.config_dir).unwrap();
            std::fs::write(self.paths.config_file(), text).unwrap();
        }

        /// The ids there are, each with what it's marked with.
        fn listed(&self) -> Vec<(String, String)> {
            list(&self.paths, None)
                .into_iter()
                .map(|session| (session.id.clone(), session.label()))
                .collect()
        }
    }

    fn with_config_dir(dir: &Path) -> Profile {
        Profile {
            config_dir: Some(dir.to_path_buf()),
            ..Profile::new(ToolId::Claude)
        }
    }

    fn with_env(tool: ToolId, name: &str, value: &Path) -> Profile {
        let value = value.to_str().unwrap().to_owned();
        Profile {
            env: [(name.to_owned(), value)].into(),
            ..Profile::new(tool)
        }
    }

    fn marked(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter()
            .map(|(id, label)| ((*id).to_owned(), (*label).to_owned()))
            .collect()
    }

    #[test]
    fn every_profiles_config_dir_is_looked_in_and_shows_the_profile() {
        let mut home = Home::new();
        home.save(&home.paths.in_home(".claude"), "a-usual");
        let (work, side) = (home.path("claude-work"), home.path("claude-side"));
        home.save(&work, "b-work");
        home.save(&side, "c-side");
        home.profile("work", with_config_dir(&work));
        let side = with_env(ToolId::Claude, "CLAUDE_CONFIG_DIR", &side);
        home.profile("side", side);
        // Nobody logged in there yet.
        home.profile("new", with_config_dir(&home.path("not-there")));
        assert_eq!(
            home.listed(),
            marked(&[
                ("a-usual", "claude"),
                ("b-work", "claude:work"),
                ("c-side", "claude:side"),
            ])
        );
    }

    #[test]
    fn a_shared_config_dir_is_listed_once_with_every_way_to_start_there() {
        let mut home = Home::new();
        let (usual, work) = (home.paths.in_home(".claude"), home.path("Claude-Work"));
        home.save(&usual, "a-usual");
        home.save(&work, "b-work");
        home.profile("work", with_config_dir(&work));
        // The same place in other words.
        home.profile("again", with_config_dir(&work.join("projects").join("..")));
        home.profile("main", with_config_dir(&usual));
        if cfg!(windows) {
            let shouted = work.to_str().unwrap().to_uppercase();
            let shouted = with_env(ToolId::Claude, "CLAUDE_CONFIG_DIR", Path::new(&shouted));
            home.profile("env", shouted);
        }
        let everyone = if cfg!(windows) {
            "claude:again, claude:env, claude:work"
        } else {
            "claude:again, claude:work"
        };
        assert_eq!(
            home.listed(),
            marked(&[("a-usual", "claude, claude:main"), ("b-work", everyone)])
        );
    }

    #[test]
    fn a_profile_counts_only_for_the_config_dir_its_own_tool_gets() {
        let mut home = Home::new();
        let (one, two) = (home.path("one"), home.path("two"));
        home.save(&home.paths.in_home(".claude"), "a-usual");
        home.save(&one, "b-one");
        home.save(&two, "c-two");
        // Without one of its own it uses the usual place, as no profile does.
        let mut args_only = Profile::new(ToolId::Claude);
        args_only.args = vec!["--verbose".to_owned()];
        home.profile("args", args_only);
        // For a `claude` started from inside Codex: `codex` can't resume it.
        home.profile("other", with_env(ToolId::Codex, "CLAUDE_CONFIG_DIR", &two));
        // Both ways: the launcher sets `config_dir` last.
        let both = Profile {
            config_dir: Some(one.clone()),
            ..with_env(ToolId::Claude, "CLAUDE_CONFIG_DIR", &two)
        };
        home.profile("both", both);
        assert_eq!(
            home.listed(),
            marked(&[("a-usual", "claude"), ("b-one", "claude:both")])
        );
    }

    #[test]
    fn a_relative_config_dir_is_the_one_the_profile_gets_when_started_from_here() {
        let mut home = Home::new();
        home.save(&home.path("side"), "a-here");
        home.save(&home.path("projects/side"), "b-projects");
        let side = with_env(ToolId::Claude, "CLAUDE_CONFIG_DIR", Path::new("side"));
        let elsewhere = Profile {
            cwd: Some(home.path("projects")),
            ..side.clone()
        };
        home.profile("here", side);
        home.profile("there", elsewhere);
        assert_eq!(
            home.listed(),
            marked(&[("a-here", "claude:here"), ("b-projects", "claude:there")])
        );
    }

    #[test]
    fn the_users_own_variable_is_still_the_same_place_when_resuming_elsewhere() {
        let mut home = Home::new();
        // As `Paths` has it when the user set CLAUDE_CONFIG_DIR=own.
        let own = home.path("own");
        home.paths.tool_dirs.push((ToolId::Claude, own.clone()));
        home.save(&own, "a-own");
        home.save(&home.paths.in_home(".claude"), "b-not-used-now");
        let session = |home: &Home| {
            let all = list(&home.paths, None);
            assert_eq!(home.listed(), marked(&[("a-own", "claude")]));
            SavedSession {
                dir: Some(home.tmp.path().to_path_buf()),
                ..all[0].clone()
            }
        };
        let resume = |home: &Home| resume_plan(&session(home), |_| Some("/bin/claude".into()));
        let spec = resume(&home).unwrap();
        assert_eq!(spec.profile, None);
        assert_eq!(spec.env, [("CLAUDE_CONFIG_DIR".to_owned(), own.into())]);

        // Nobody set it: that isn't the same as naming the usual place.
        home.paths.tool_dirs.clear();
        std::fs::rename(home.path("own"), home.path("old")).unwrap();
        std::fs::remove_dir_all(home.paths.in_home(".claude")).unwrap();
        home.save(&home.paths.in_home(".claude"), "a-own");
        assert_eq!(resume(&home).unwrap().env, []);
    }

    #[test]
    fn a_config_that_cannot_be_read_does_not_hide_the_usual_place() {
        let mut home = Home::new();
        let work = home.path("claude-work");
        home.save(&home.paths.in_home(".claude"), "a-usual");
        home.save(&work, "b-work");
        home.profile("work", with_config_dir(&work));
        std::fs::write(home.paths.config_file(), "[profiles.work\n").unwrap();
        assert_eq!(home.listed(), marked(&[("a-usual", "claude")]));
    }

    #[test]
    fn a_tool_that_is_not_listed_yet_has_its_places_too() {
        let mut home = Home::new();
        let work = home.path("codex-work");
        home.profile("work", with_env(ToolId::Codex, "CODEX_HOME", &work));
        let dirs = |tool| -> Vec<PathBuf> {
            let places = places(&home.paths, &home.config, adapters::get(tool).as_ref());
            places.into_iter().map(|place| place.dir).collect()
        };
        let usual = |name: &str| home.paths.in_home(name);
        assert_eq!(dirs(ToolId::Codex), [usual(".codex"), work]);
        assert_eq!(dirs(ToolId::Gemini), [usual(".gemini")]);
    }
}
