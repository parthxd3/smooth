//! Plugins: programs of others that answer in the search and say something on the bar. Each is off until somebody switches
//! it on, and none runs while its island cannot be seen.
use crate::app::{file, App, Tick};
use crate::jobs;
use crate::state::*;
use crate::views::topic;
use smooth_core::config::Island;
use smooth_core::i18n::tr;
use smooth_core::layout::first_line;
use smooth_core::plug::{self, Plugin, Then};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn folder() -> PathBuf {
    file("plugins")
}
/// Read the manifests of all of them. What is wrong with one is told instead.
fn read() -> Vec<Result<Plugin, (String, String)>> {
    let mut v: Vec<_> = std::fs::read_dir(folder())
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().join("plugin.toml").is_file())
        .map(|e| {
            let id = e.file_name().to_string_lossy().into_owned();
            let text = std::fs::read_to_string(e.path().join("plugin.toml")).map_err(|e| e.to_string());
            text.and_then(|t| plug::plugin(&id, &t)).map_err(|why| (id, why))
        })
        .collect();
    v.sort_by_key(|p| p.as_ref().map_or_else(|e| e.0.clone(), |p| p.id.clone()));
    v
}

impl App {
    pub fn read_plugins(&mut self) {
        jobs::work(&self.link, "plugins", read, |a, all| {
            (a.st.plugins, a.st.plugin_trouble) = (vec![], vec![]);
            for p in all {
                match p {
                    Ok(p) => a.st.plugins.push(p),
                    Err(e) => a.st.plugin_trouble.push(e),
                }
            }
            a.dirty |= topic::VIEW | topic::SCRIPT;
        });
    }
    /// The command of a plugin was chosen in the search.
    pub fn run_plugin(&mut self, id: &str, n: usize, text: &str) {
        let Some(c) = self.st.plugin(id).and_then(|p| p.command.get(n)).cloned() else { return };
        self.close(true);
        if self.run.hands_off {
            return;
        }
        let (dir, text) = (folder().join(id), text.to_string());
        let wait = (c.then != Then::Nothing).then_some(Duration::from_secs(30));
        jobs::work(
            &self.link,
            "plugin",
            move || (jobs::run(&c.run, Some(&dir), &text, wait), c),
            |a, (said, c)| {
                let Some(said) = said else { return a.say(tr("That did not work"), &c.name) };
                let said = said.trim();
                match c.then {
                    Then::Nothing => {}
                    Then::Show => a.say(&c.name, &said.chars().take(400).collect::<String>()),
                    _ if said.is_empty() => a.say(tr("That did not work"), &c.name),
                    Then::Copy => a.act(Act::Copy(said.into()), a.keyboard()),
                    Then::Open => a.act(Act::Url(first_line(said, 2000)), a.keyboard()),
                }
            },
        );
    }
    /// Ask those islands that are due, and come back when the next one is.
    pub fn ask_plugins(&mut self) {
        let now = Instant::now();
        let chips: Vec<_> = self.st.chips().map(|(id, n, c)| (id.to_string(), n, c.run.clone(), c.every)).collect();
        self.plug_due.retain(|k, _| chips.iter().any(|c| (&c.0, c.1) == (&k.0, k.1)));
        for (id, n, run, every) in chips {
            let due = self.plug_due.entry((id.clone(), n)).or_insert(now);
            if *due > now {
                continue;
            }
            *due = now + Duration::from_secs(every as u64);
            let dir = folder().join(&id);
            let limit = Duration::from_secs(every.min(30) as u64);
            jobs::work(
                &self.link,
                "plugin",
                move || jobs::run(&run, Some(&dir), "", Some(limit)),
                move |a, said| {
                    let line = said.map(|s| first_line(&s, 40)).unwrap_or_default();
                    if a.st.said.get(&(id.clone(), n)) != Some(&line) {
                        a.st.said.insert((id, n), line);
                        a.dirty |= topic::SCRIPT;
                    }
                },
            );
        }
        if let Some(next) = self.plug_due.values().min().copied() {
            self.at(Tick::Plugins, next);
        }
    }
    pub fn click_chip(&mut self, id: &str, n: usize) {
        let Some(click) = self.st.plugin(id).and_then(|p| p.island.get(n)).map(|c| c.click.clone()) else { return };
        if click.trim().is_empty() {
            self.plug_due.remove(&(id.to_string(), n));
            self.later(Tick::Plugins, 0);
        } else {
            self.follow(&click);
        }
    }
    pub fn switch_plugin(&mut self, id: &str) {
        let island = self.st.plugins.iter().any(|p| p.id == id && !p.island.is_empty());
        let id = id.to_string();
        self.set(move |c| {
            if let Some(i) = c.plugins.on.iter().position(|x| *x == id) {
                c.plugins.on.remove(i);
                return;
            }
            c.plugins.on.push(id);
            if island && !c.bar.order.contains(&Island::Plugins) {
                c.bar.order.push(Island::Plugins);
            }
        });
        self.dirty |= topic::SCRIPT;
    }
}
/// When each island of a plugin is asked again.
pub type Due = HashMap<(String, usize), Instant>;
