//! Plugins: a folder with a `plugin.toml` that names programs. Nothing of them is loaded into the shell; it starts them, reads
//! what they say, and shows it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Plugin {
    /// The name of its folder, which is what it is known by.
    #[serde(skip)]
    pub id: String,
    pub name: String,
    pub about: String,
    pub command: Vec<Command>,
    pub island: Vec<Chip>,
}
/// Something the search can start.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Command {
    pub name: String,
    /// `dice` lets `dice 20` pass `20` on.
    pub word: String,
    pub run: String,
    pub then: Then,
}
/// What becomes of what the command says.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Then {
    #[default]
    Nothing,
    Show,
    Copy,
    /// Open the address or file it names.
    Open,
}
/// A few words on the bar.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct Chip {
    pub name: String,
    pub run: String,
    /// In seconds.
    pub every: u32,
    /// What a click opens, as in a shortcut. Without it a click asks again.
    pub click: String,
}
impl Default for Chip {
    fn default() -> Self {
        Chip { name: String::new(), run: String::new(), every: 60, click: String::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlugCfg {
    /// The folders of those that may run.
    pub on: Vec<String>,
}

/// Read the manifest of the plugin in this folder.
pub fn plugin(id: &str, manifest: &str) -> Result<Plugin, String> {
    let mut p: Plugin = toml::from_str(manifest).map_err(|e| e.message().to_string())?;
    p.id = id.into();
    if p.name.trim().is_empty() {
        p.name = id.into();
    }
    p.command.retain(|c| !c.name.trim().is_empty() && !c.run.trim().is_empty());
    p.island.retain(|c| !c.run.trim().is_empty());
    for c in &mut p.island {
        c.every = c.every.clamp(5, 86400);
        if c.name.is_empty() {
            c.name.clone_from(&p.name);
        }
    }
    if p.command.is_empty() && p.island.is_empty() {
        return Err("no command and no island".into());
    }
    Ok(p)
}

/// How well a search fits a command, and what is passed on to it.
pub fn asked<'q>(c: &Command, q: &'q str) -> Option<(i32, &'q str)> {
    let q = q.trim();
    let (first, rest) = q.split_once(' ').unwrap_or((q, ""));
    if !c.word.is_empty() && first.to_lowercase() == c.word.to_lowercase() {
        return Some((980, rest.trim()));
    }
    crate::search::score(q, &c.name).map(|s| (s, ""))
}

/// One to begin with, for the settings to copy.
pub const EXAMPLE: &str = r#"name = "Hello"
about = "Shows how a plugin is made"

# In the search: "say good morning". What follows the word is in the variable SMOOTH_TEXT.
[[command]]
name = "Say something"
word = "say"
run = "powershell -NoProfile -Command $env:SMOOTH_TEXT.ToUpper()"
then = "show"   # or "copy", "open", "nothing"

# On the bar: the first line of what the program says.
[[island]]
name = "Free memory"
run = "powershell -NoProfile -Command [int]((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory/1024)"
every = 60
click = "taskmgr.exe"
"#;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_the_example() {
        let p = plugin("hello", EXAMPLE).unwrap();
        assert_eq!((p.id.as_str(), p.name.as_str(), p.command.len(), p.island.len()), ("hello", "Hello", 1, 1));
        assert_eq!((p.command[0].then, p.island[0].every), (Then::Show, 60));
        assert_eq!(asked(&p.command[0], "Say good  morning "), Some((980, "good  morning")));
        assert!(asked(&p.command[0], "say some").is_some());
        assert_eq!(asked(&p.command[0], "xyz"), None);
    }
    #[test]
    fn mistakes_are_told_and_nothing_runs_too_often() {
        assert!(plugin("a", "name = ").is_err());
        assert!(plugin("a", "name = \"x\"").is_err(), "it does nothing");
        assert!(plugin("a", "[[command]]\nname = \"x\"\nrun = \"y\"\nthen = \"explode\"").is_err());
        let p = plugin("a", "[[island]]\nrun = \"y\"\nevery = 0").unwrap();
        assert_eq!((p.island[0].every, p.island[0].name.as_str()), (5, "a"));
    }
}
