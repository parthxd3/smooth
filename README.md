<p align="center"><img src="docs/images/banner.webp" width="100%" alt="The bar over three wallpapers: its glass takes their colours while the pill shows music, a message and the volume"></p>
<h1 align="center">Smooth</h1>
<p align="center">A shell for Windows 11: a floating bar of glass islands, and one pill that grows into whatever you need.</p>
<p align="center"><a href="https://github.com/parthxd3/smooth/releases/latest">Download</a> · <a href="https://discord.gg/ypYdthMUR6">Discord</a> · <a href="CHANGELOG.md">What is new</a></p>

![Dark theme: quick settings, home panel and Start above the bar](docs/images/dark.jpg)

Smooth takes the place of the taskbar, the Start menu, Alt+Tab and the quick settings. It is one native program
written in Rust, drawn by the compositor that Windows itself uses. No browser engine, no background service, no account.

> **State: 0.6, early.** It runs, and it is careful with your taskbar, but it is young, so expect
> rough edges. `smooth --try` starts it next to the normal taskbar and changes nothing.

<p align="center"><a href="https://discord.gg/ypYdthMUR6"><img src="docs/images/discord.webp" width="100%" alt="Join us on Discord: get help, show your desktop, talk to the people who build it"></a></p>

## What it does

**The bar** has one island per thing: apps, date and weather, memory, processor, disks, network, AI plan limits, GitHub
activity, screen time, wallpaper. Drag islands and apps to reorder them. Icons grow under the pointer, windows show live
previews that can be dragged to where the window should go, a program that wants you turns amber. It appears on every
screen, at the bottom or at the top, and always in the middle, whatever is on it. It can hide by itself, always or only
while a window reaches it: touch the edge of the screen and it comes out from under the pointer, spreading to both
sides.

Hover over a player on the bar to play, pause or skip tracks from its window preview. Smooth shows the controls the
player offers to Windows when it can match the app to a single media session. Turn off *Settings → Home panel → Music*
to hide these controls.

**It answers to the touch.** Icons give way when pressed and hop when they open something, until its window is there. Buttons
light up from the point of the click, islands rise to meet the pointer. There is a calm style without the bounces, and
three speeds.

**The pill** in the middle shows what matters now: the music with a live sound wave, a running timer, the next event, a
notification, a volume change, a microphone or camera in use, a login code to copy. Click it and it becomes the home panel:

- player with seeking, timer and focus mode;
- stash: the last things you copied, and files you dropped on the pill, ready to be dragged out again into any program;
- to-do list, notifications, calendar. “Dentist at 3 pm tomorrow” is enough to add an event.

A finished download waits there to be dragged where it belongs, and a meeting with a link gets a button to join it.

**What you copied** opens with <kbd>Win</kbd>+<kbd>V</kbd>: texts, links, colours, files, and pictures you can actually see.
Type to search, arrows to choose, and <kbd>Enter</kbd> puts it right where you were typing. What you use often can be kept for good.
<kbd>Ctrl</kbd>+<kbd>Space</kbd> marks several to paste in a row, and a right click changes capitals, tidies JSON or takes the tracking out of a link.
Short texts with a name can be typed in any program: a semicolon and the name, such as `;sig`, becomes the text.

**A screenshot** flies into the pill and waits there for a few seconds. Drag it straight into a chat or a folder, or point at it for a
closer look and draw on it. If you do nothing, it goes away by itself, and is in the list if you need it later.

![The clipboard list and a screenshot in the pill](docs/images/clipboard.jpg)

**Start and search** open with the Windows key: apps, Steam games, settings, files, sums, a few words with a meaning
of their own (`timer 10`, `yt lo-fi`, `gh rust`), and the web. A right click on an app pins it, runs it as administrator, shows where
its file is, or uninstalls it.

Files found there have a preview, and can be renamed, copied, moved, packed and deleted on the spot.

**Workspaces** remember which windows are open, where they are, and which files and sites belong to them. A click, a shortcut or a word in the
search brings all of it back. Under *Settings → Workspaces* you can also divide the screen into zones of your own. What the windows of an app
always do (stay on top, open maximised, on one screen, in one zone) is in its menu on the bar, together with its recent files and tasks.

**Automations** do something when something happens: `headphones = spotify:; volume 30`, `weekdays 18:00 = quiet on`. *Settings → Automations*
lists what is understood. Nothing is watched for them: Windows says when things change.

**Your phone** can send files and text to the computer, and fetch them, without an app. Search for *Phone* and point its camera at the code.
Both have to be in the same network, and the page is only there while the panel is open. The connection is not encrypted, so use it in networks you
trust. Windows may ask once whether Smooth may be reached from the network.

**Claude** can summarise, correct, rewrite, shorten or translate a selected text, and put the result where the text was. It is off until you switch it on
under *Settings → AI* and enter a key of your own for the [Claude API](https://platform.claude.com), which bills your account for each request.

**Alt+Tab** shows live windows. Type to filter, press a number to jump, Delete to close.

**AI plan limits** of all your accounts are one small mark on the bar, a ring for each that empties as the plan is used,
quiet until little is left. A click shows how much of every limit is left, when it starts over, and whether it will last at
this pace. The numbers come from what other programs keep on your computer: [T3 Code](https://github.com/pingdotgg/t3code)
(every account you use in it), the Claude app, Claude Code, Codex, or [any file or address of your own](#limits-from-anywhere).

**Agents.** If you let several of them work in T3 Code, the pill can tell you when one is done, has a question or needs your
permission, and a click opens that thread. Off until you switch it on under *Notifications*.

**Quick settings** hold Wi-Fi, Bluetooth, sound output, a volume and an output for every app, USB drives to unplug safely, brightness (external monitors too), power
mode, colour picker, night light, and the icons other programs keep in the notification area.

**Capture** opens with <kbd>Alt</kbd>+<kbd>Z</kbd>: record the screen, save what happened in the last seconds, or take a picture, also in
games. The graphics card does the work. The last seconds are only kept if you switch that on, and only in memory.

**Widgets on the desktop** lie under your windows: clock, weather, agenda, notes, music, to-do list, calendar, timer and more. Choose them
under *Settings → Desktop widgets* and drag them where you like.

**The mouse** moves a window from anywhere on it while you hold <kbd>Win</kbd>, and resizes it with the right button. The wheel changes the
volume over the bar, and everywhere with <kbd>Win</kbd>.

**Windows itself** has its options in one place under *Settings → Windows options*, and *Startup apps* shows what starts when you sign in,
with a switch for each. *Free up space* finds old temporary files, large files, and apps you have not opened for months, and deletes nothing
without asking.

**Lights** of the motherboard, the graphics card, the case and the mouse follow the desktop, with 40 effects: northern lights, waves, a
thunderstorm, candles, falling snow, a neon sign or fireworks, the beat of the music and the colours of the album cover, a ring for every key,
the sun and the weather outside, the time, or what is on the screen. One picture can run across all devices. Off until you switch it on under *Settings → Lights*, where each
device can also have a look of its own or be left alone. Smooth itself speaks to boards by Gigabyte (with the headers for fans and strips), to some of their
NVIDIA cards, and to most of the newer devices by Razer. Memory, coolers and everything else follow through [OpenRGB](https://openrgb.org).
For memory, install [PawnIO](https://pawnio.eu) first, a signed driver, and then OpenRGB with *Install System Service*: Windows lets nobody else
reach it, and Smooth itself never runs as administrator. The page shows which of the two is missing. Smooth stores nothing in the hardware.

**Connections** to other computers and devices have a window of their own, with tabs: SSH, SFTP, FTP, Telnet, plain TCP and serial ports, and
PowerShell, the Command Prompt, Git Bash and Linux on this one. Open it from the menu of the bar, or type `ssh user@host` or `com3 115200`
into Start. It takes over what PuTTY has saved, knows keys, jump hosts and tunnels, and can save a session to a file. Over SFTP and FTP it
shows the files on the other side; drop some into the window to upload them. SSH is the client that comes with Windows, so your keys, your
`~/.ssh/config` and the computers you already trust are used. Passwords are asked for each time and never stored.

**The whiteboard** has a button on the bar. Its panel chooses the tool, colour, thickness, paper and board, and opens the board itself or lets
you draw on what is on the screen. Pages have no edges: the wheel moves them, <kbd>Ctrl</kbd>+wheel zooms, and the right button erases.
Every tool has a letter, colours are <kbd>1</kbd>…<kbd>8</kbd>, <kbd>Shift</kbd> keeps lines straight, and <kbd>F11</kbd> fills the screen.
What is chosen can be made larger or smaller, put in front or behind, and turned from handwriting into text.

Sums written by hand or typed are answered next to the line. *Solve maths* in the panel or the window switches that off. It knows:

| | |
|---|---|
| Arithmetic | fractions, powers, roots, `%`, `5!`, `\|x\|`, `sin 60°`, `log₂8`, `ncr(49; 6)`, `gcd`, `median`, complex numbers; √8 stays `2√2` and is also given as a number |
| Letters | `(x+2)(x−3) =` multiplies out, `x²−9 =` takes apart, and formulas such as `F = ma` use the values on the page |
| Equations | of any degree, with `sin`, `eˣ` or fractions, several with several unknowns, and inequalities such as `x² < 2` |
| Calculus | `d/dx`, `f'(x)`, `∫` with and without limits, `Σ`, `Π` and `lim` |
| Pictures | `y = x² − 4` becomes a graph with its zeros and turning points |
| Units | `10 km in miles =`, `20 °C in °F =` |

Choose an answer to see the steps that lead to it. If a line was misread, choose it, press the pencil and type what it says: the whiteboard learns
your handwriting that way, and reads the next lines better.

Pages stay on your computer and can be copied or saved as pictures. For keys of your own, `whiteboard` and `draw on screen` are names under
*Settings → Shortcuts*. To take the button off the bar, use *Settings → Bar → Islands → Whiteboard*.

![Light theme: weather, home panel and Start](docs/images/light.jpg)

Colours follow the wallpaper. There is a dark and a light theme, keyboard control everywhere, names and values for screen readers,
and no movement when Windows is told to show no animations.

**Languages:** English, Čeština, Deutsch, Español, Français, Italiano, Magyar, Polski, Português, Tiếng Việt, Türkçe, Русский, 日本語,
简体中文, 繁體中文 and 한국어. Smooth follows the display language of Windows, or the one you choose under *Settings → General*. A better word
or another language is [a small change](CONTRIBUTING.md#languages).

| Keys | |
|---|---|
| <kbd>Win</kbd> or <kbd>Ctrl</kbd>+<kbd>Esc</kbd> | Start and search |
| <kbd>Win</kbd>+<kbd>1</kbd>…<kbd>9</kbd> | that app on the bar; with <kbd>Shift</kbd> a new window |
| <kbd>Win</kbd>+<kbd>A</kbd> | quick settings |
| <kbd>Win</kbd>+<kbd>N</kbd> | notifications in the home panel |
| <kbd>Win</kbd>+<kbd>Ctrl</kbd>+<kbd>V</kbd> | volume of each app, and where the sound goes |
| <kbd>Win</kbd>+<kbd>B</kbd> | focus the first notification-area icon in quick settings. Use the arrows to choose one and <kbd>Shift</kbd>+<kbd>F10</kbd> or the Menu key to open its menu |
| <kbd>Win</kbd>+<kbd>V</kbd> | what you copied; <kbd>Ctrl</kbd>+<kbd>Enter</kbd> copies it without pasting, <kbd>Ctrl</kbd>+<kbd>P</kbd> keeps it, <kbd>Ctrl</kbd>+<kbd>Tab</kbd> shows only pictures, texts or files |
| <kbd>Alt</kbd>+<kbd>Tab</kbd> | windows; with the key above <kbd>Tab</kbd> only those of the app in front |
| <kbd>Win</kbd>+<kbd>Shift</kbd>+<kbd>A</kbd> | the microphone off for every program, or on again |
| <kbd>Alt</kbd>+<kbd>Z</kbd> | the panel to record the screen |
| <kbd>Win</kbd>+drag | moves the window under the pointer; with the right button it is resized; <kbd>Shift</kbd> shows your zones |
| <kbd>Win</kbd>+wheel | volume |
| <kbd>Win</kbd>+<kbd>Alt</kbd>+<kbd>1</kbd>…<kbd>0</kbd> | puts the window in front in a third, a quarter, two thirds or the centre of the screen |
| middle click on an app | new window by default. Turn on *Settings → Bar → Apps → Middle-click to close an app* to close all its windows instead |
| drag a window's preview | move the window there, also to another screen; <kbd>Esc</kbd> puts it back |
| right click | menu; <kbd>Shift</kbd>+right click on a notification-area icon to pin it, unpin it or end its program |

Each of these can be handed back to Windows in the settings.

Turn on *Settings → Bar → Floating panels* to open Start, search, quick settings and other panels above the bar without moving its icons.
If the bar is at the top, panels open below it. Turn the switch off to let the islands expand again.

To show the bar on the main monitor alone, turn off *Settings → Bar → On every screen*. With a bar on every screen, *Open apps* below it chooses
whether each shows all open apps or only those with a window on that screen.

Turn on *Settings → Bar → Islands → Show desktop* for a button in the corner that works like <kbd>Win</kbd>+<kbd>D</kbd>.
Click it to show the desktop and click again to bring your windows back. Drag it along the bar to move it.

To keep a notification-area icon on the bar, open quick settings and choose *Pin icons* beside *In the background*.
You can also use *Settings → Bar → Tray icons*. Pinned icons appear together while their apps are running.
Drag the group to move it. When space runs out, select the count to see the rest in quick settings.

## Your taskbar always comes back

Replacing a part of the system is only acceptable if it can never leave you without one.

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Smooth quits, crashes or is killed, even together with its process tree, that one
  puts the taskbar back. After a crash it also starts Smooth again, unless it had been running for less than a minute.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.
- If all else fails: `smooth --restore`.

## Getting it

Download `smooth.exe` from the [latest release](https://github.com/parthxd3/smooth/releases/latest). It is one file:

```
smooth.exe --try        beside the Windows taskbar, no keys taken
smooth.exe              the real thing
smooth.exe --install    copies it to your programs, with a shortcut, or brings that copy up to date
```

The file is not signed, so Windows may warn about it the first time. To build it yourself, get [Rust](https://rustup.rs) and the
Visual Studio C++ build tools, and run `cargo build --release`; the program is then in `target\release`.

`--quit` ends it, and `--uninstall` (or *Installed apps* in Windows) removes it, with everything it added elsewhere. Settings, to-dos and the rest live in
`%LOCALAPPDATA%\Smooth`; `config.toml` can be edited by hand. They are only deleted if you say so.

Needs Windows 11 on x64. So far it has run on one build of Windows, 26300.

**Updates** come from inside, from the latest release on GitHub. When there is a new version, the pill says so; a click shows what is new, and
*Update now* brings it. Otherwise the installed copy brings it by itself once you have been away for five minutes or have locked the computer,
and never during a game, a film or a recording. The file must be exactly the one that was published. Smooth is back within a second or two,
with the timer still running, and if the new version does not start, the old one takes its place again. *Settings → About* has a switch for
installing by itself, and one to stop looking.

## What it costs

Release build, Ryzen 7 9800X3D, Radeon RX 7900 XTX, Windows 11 build 26300, December 2026:

| | |
|---|---|
| Program file | 6 MB, nothing beside it |
| From starting it to seeing the bar | 120–150 ms |
| Private memory, one 1080p screen | 25 MB; 36 MB after Start has shown its apps |
| Private memory, three screens | 37 MB |
| Processor while nothing is touched | 0.4–0.9 % of one core (of sixteen), with the memory, processor and disk islands on |
| The guard process | under 1 MB |

The interface sleeps between events, and the compositor moves things at the refresh rate of each screen without it. Processor
time at rest comes from reading the load for the islands every two seconds, and from the sound wave while music plays.

## Privacy

There is no telemetry and no account. One thing is on from the start, and can be switched off under *Settings → About*: a few times a
day Smooth asks GitHub whether there is a new version. GitHub sees what it sees of every visitor, an address and the name of the program. Everything
else talks to the network only once you switch it on:

| | |
|---|---|
| New versions | nothing about you or your computer, to [GitHub](https://github.com/parthxd3/smooth/releases) |
| Weather | what you type to find your town, then its coordinates, to [Open-Meteo](https://open-meteo.com) |
| GitHub activity | your public contributions page, once you enter a user name |
| Calendars | the `.ics` addresses you add |
| AI plan limits | the `https://` addresses you add, if any |
| Connections | only the computers you connect to |
| A text for Claude | that text and what to do with it, to [Anthropic](https://www.anthropic.com), each time you click what to do. Your key is kept encrypted by Windows |
| Phone | nothing outside your network; a page on your computer that only somebody with the code can open, while the panel is open |
| Plugins | whatever the programs do that you switch on |

Login codes are found by looking at notifications on your computer, stay there, and are never written to the disk unless you
pin one. The clipboard list, pictures included, is a folder on your computer and nothing else. It can be switched off, and
leaves out what password managers mark as private. AI plan limits come from files T3 Code, the Claude app and Codex keep on
your computer and from the status line of Claude Code, which you can connect and disconnect in the settings; Smooth never
signs in anywhere for them. The pictures of people in notifications come from the list of notifications Windows keeps, which
is only read while the home panel, the pill or login codes need it.

## Limits from anywhere

*Settings → AI → Something else* takes the path of a JSON file or an `https://` address. Whatever can write this
can put a limit on the bar:

```json
{
  "name": "Budget",
  "windows": [{ "label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200 }]
}
```

`used` is a percentage unless there is an `of`. `resets_at` is a date or Unix seconds, `minutes` is how long the limit runs; both
may be left out. For several accounts, give a list of these, or `{"accounts": [...]}`. The file is read again every few minutes.

## Plugins

A plugin is a folder with a `plugin.toml` in it, under `%LOCALAPPDATA%\Smooth\plugins`. *Settings → Automations* opens that folder and switches
plugins on. A plugin runs with your rights, so it can do everything you can: switch on only what you trust.

```toml
name = "Dice"
about = "Rolls one"

[[command]]            # in the search: "dice 20"
name = "Roll a die"
word = "dice"          # what follows it is in the variable SMOOTH_TEXT
run = "python roll.py"
then = "show"          # or "copy", "open", "nothing"

[[island]]             # on the bar: the first line the program says
name = "Build"
run = "powershell -File build-state.ps1"
every = 60             # seconds, and only while the bar can be seen
click = "https://example.com/builds"
```

Commands start in the folder of the plugin. One whose answer is shown, copied or opened has 30 seconds for it.

## Known limits

- Virtual desktops and Win+Tab stay with Windows.
- Night light and casting have no public interface, so those tiles open the page Windows has for them.
- While a program that runs as administrator is in front, Windows keeps its keys from normal programs, so the Windows key and
  Alt+Tab behave as usual there.
- Some parts have only been tested with made-up data, because the computer they were written on does not have the hardware:
  battery, laptop brightness, joining a Wi-Fi network, lights of memory, serial ports, unplugging
  a USB drive.
- Telnet, plain TCP and FTP are not encrypted, and FTP over TLS is not supported. Use SSH and SFTP where you can.
- Not tried at all: touch screens, input method editors, games in exclusive full screen, ARM64.

## The code

| | |
|---|---|
| [`crates/motion`](crates/motion) | springs that can be interrupted at any moment |
| [`crates/shapes`](crates/shapes) | colours, palettes from a wallpaper, rectangles |
| [`crates/compose`](crates/compose) | glass, shadows, text and springs on the Windows compositor |
| [`crates/core`](crates/core) | everything decided without asking Windows; fully unit-tested |
| [`crates/platform`](crates/platform) | windows, sound, media, notifications, network, taskbar |
| [`crates/shell`](crates/shell) | the program |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why. [CONTRIBUTING.md](CONTRIBUTING.md) says how to change it.
The film and the banner above are code too: see [`film`](film).

## Licence

The program is free software under the [GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose` can be used in anything, under
MIT or Apache 2.0. Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0. How to speak to lights was learned from
[OpenRGB](https://openrgb.org), GPL 2.0 or later.

Smooth is an independent project, not affiliated with or endorsed by Microsoft. Windows is a trademark of Microsoft.
