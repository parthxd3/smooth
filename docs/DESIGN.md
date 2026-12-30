# How Smooth works

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, palettes, rectangles       ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a pill able to grow into a panel without any window being
resized. With *Floating panels* enabled, the same pair draws the panel separately and leaves the islands in place.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Glass

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`).

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the position and the velocity at that moment and the next spring starts from there. This avoids asking
the compositor, whose answer would be a frame old.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back. All islands set out from the pointer: the delay grows
  with the distance to it, and what is close starts smaller and is damped less, so it swings further. That is why the bar looks fullest where the
  pointer is. A carrier that is called back halfway turns around where it is.
- An app icon is two visuals. The outer one glides along the bar and grows under the pointer, by an expression; the inner one is squashed by a click
  and hops.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.
A program with no icon in its file is asked for the one its window shows.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.

Windows opens its own Start when Win is released and no other key came in between, so a key without a meaning is slipped in. While some games
run, even minimised, Windows takes no keys from other programs. That is tried out at every press of Win. If it fails, Windows never hears
that Win is down, and what it would have done with Win+E and the like is done by the shell (`Key::Native`). In a game only Win on its own and Alt+Tab
are taken, everything else stays with Windows.

Not everything that changes the volume is a key. A gesture on the touchpad goes straight to Explorer, which shows its bubble. When that window
appears and the volume changes at the same moment, the window is hidden and the pill speaks instead (`core/bubble.rs`). One without the other is
somebody else's business: a program that sets the volume by itself, or the brightness, which has the same window.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. There is room for 60 pictures and 150 other things; what is kept for good does not count.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and the pill says so.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then flies from
the pointer to its place in the pill. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes, and a screenshot that nobody took flies back into the pill.

## Things that wait

Many of the small helpers would be easy with a timer. None of them has one.

- **Downloads**: Windows says when a name changes in the folder (`platform/landing.rs`). A download is complete when a browser gives it its real name.
- **Texts at hand** are recognised by the thread of the keyboard hook (`core/typed.rs`). It remembers the word after a semicolon and nothing else, and without such
  texts it does not look. A dead key that has begun is left alone.
- **Automations** compare how things are with how they were (`core/auto.rs`) whenever the shell hears of a change anyway. Only a time of day has an appointment.
- **Rules for apps** are applied to windows that are new, once; what somebody does with the window later is theirs.
- **Plugins** and the command of one's own are asked while the bar can be seen, never while it is hidden or a game runs.
- **Free up space** looks when the page opens, in several folders at a time.

## The phone

`platform/phone.rs` is a web server of a few hundred lines that exists as long as the panel does: `App::drop_panel` ends it, whichever way the panel goes.
It listens on the one address of the local network, not on all of them. The address in the code has 22 random characters, and a request without them gets
nothing, not even a hint. The name of the host is compared as well, so a page elsewhere cannot talk to it through the browser of the phone. Names of files lose
everything that could lead out of the folder, and a file has another name until it is complete. There is no encryption: a certificate the phone does not know would
only teach people to click warnings away. The panel says so by asking for a network one trusts.

## Claude

One click sends one text, and `App::ask` is the only place that does. It speaks to the Messages API over WinHTTP like everything else here; the
official library for Rust needs an asynchronous runtime, a newer compiler and a C compiler, for one request. A text that is too long is refused, never cut in silence.
If the model declines, the API may answer with another one (`fallbacks`). The key is kept with DPAPI, so only this user on this computer can read it.
What the model says is text: it is shown, copied or pasted, and never followed.

## Taskbar

1. `hide` writes the current state of the taskbar to `taskbar.txt`, then sets it to hide itself and hides its windows. While the file
   exists there is something to put back.
2. The guard process waits for the main one to end, for whatever reason, and puts it back. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it.
   If Explorer is down at that moment, the guard keeps trying for ten minutes.
3. If both die, the next start (or `smooth --restore`) finds the file.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. A bar that hides by itself reserves nothing.
When our tray host forwards an app bar message to Explorer, it re-allocates the shared `APPBARDATA` block for Explorer's process and
copies Explorer's updated rectangle back, so in-process, elevated, and third-party app bars work without spawning helper processes.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the pill, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether the pill has something to say.

- The islands are one row in the middle of the screen. A pill that comes out alone takes the middle itself, and slides to its place in the row
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, Smooth listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. Smooth has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when Smooth ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking.

## Limits and faces

Plan limits are read, never asked for. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line, the history the Claude app keeps of its percentages (without when they start over; that is taken from another reading if one knows), and files or addresses in a format of our own. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used.

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Windows gives other programs the words of a notification but not its picture. That is in the original text, which Windows keeps in
`wpndatabase.db`; it is opened read-only, with the SQLite that comes with Windows, and only when there is a new notification. That there is one shows in the size and
the time of that file and its write-ahead log: asking Windows for the list takes several calls into another process for every notification in it, which with
50 of them was all the work an idle Smooth did (`core/looks.rs`). If reading ever stops working, the icon of the app
is shown instead.

The same text can say where a click leads. An address that anybody can open is opened; what only the sender understands is not guessed at, and the app
comes forward instead. A message never puts a window away, as a click on the icon does.

## Connections

`shell/term` is a program of its own that happens to be in the same file: `smooth --terminal` opens an ordinary window in its own process. The shell can be
updated, closed or crash without ending somebody's session, and a session that floods the screen takes nothing away from the shell.

`core/terminal.rs` is the terminal: bytes in, cells out, and bytes for keys and the mouse. It knows nothing of Windows and is fed with garbage in the
tests. `core/hosts.rs` reads what somebody types and what PuTTY has saved. Lines that did not change are not painted again, and nothing runs while nothing comes in.

SSH is `ssh.exe` of Windows in a pseudoconsole, and files come through its `sftp` subsystem, whose packets are in `core/sftp.rs`. That way keys, agents,
`~/.ssh/config` and known computers are where they are for every other program, and cryptography is left to those who maintain it. Where there is no terminal to
ask in, `ssh` starts this program again (`SSH_ASKPASS`) to ask for a password. The answer goes straight to `ssh`. Nothing that could be mistaken for an option is
ever handed to it as an address.

## Whiteboard

`shell/board` is a window in a process of its own, like the connections: `smooth --whiteboard`. With `screen` it has no frame, lies over everything and shows
a picture of the screen, taken before it opened, in place of the paper. Nothing of that is kept. There is one window of each kind for a data folder,
because two would write over each other's pages; a second start brings the first one forward.

`core/board.rs` is everything that needs no window: shapes, pages, undoing, what the eraser touches, and what a rough line was meant to be. Things are
kept as what they are and not as pixels, so they stay sharp at any size and black turns white on a dark board. Only the parts of the window that changed are
painted, and of a long line only the piece that is near. Nothing runs while nobody draws. When the board moves, `Pane::move_on` copies the picture
and only the strip that comes into view is painted. Windows sometimes keeps a part of the old picture on the screen after that, so 180 ms after
the last move all of it is painted once more.

The window never writes `config.toml`, which belongs to the shell. The tool, the colour and the paper have a file of their own, which the panel in the bar
and the window both write and read again when they come forward.

Sums are answered 0.9 seconds after the last change, on a thread that starts with the first of them (`board/solve.rs`). `core/hand.rs` looks for equals signs, gathers the
strokes around each, and shares them out among signs, comparing them with its own drawings of each. Their places say what is a fraction, a power or under a
root, and of the likely readings the cheapest one that makes sense counts; if none does, nothing is written. Where Windows has handwriting installed, `platform/ink.rs`
adds its opinion on single signs, with a fifth of the weight. `core/maths.rs` works out all lines of a page together, as letters may have their value in another. Below it, `read` makes a tree of a line, `algebra` reckons
with exact numbers and letters, `solve` finds what the unknowns are, `calculus` slopes, areas, sums and limits, `show` writes the answer down and `graph` chooses
what part of a curve to show. An answer that cannot be exact begins with ≈, and one that cannot be trusted is left out.
A sum that is false costs a little more, as people rarely write one.

`core/hand/learn.rs` learns from corrections. The text somebody typed is shared out among the strokes of the line, in the order they were written, and if that fits
well enough, each letter and digit is kept as it was drawn, six ways for one sign at most. They are compared like the drawings the program comes with, and something
very close to them makes everything else less likely. If it does not fit, only the line itself is remembered. A sample that was learned as another sign goes when it is put right.

`core/maths/steps.rs` writes down the way to an answer. It has rules of its own and does not ask `solve`, so a test asks
every step by itself and expects the same answer. What has no way worth showing has no button for it. An answer
with more than one line is one that shows its steps, and it goes on doing so when the line changes.

`core/sums.rs` puts the answers on the page: an answer is a text with the number of its line in `of`. It goes when the line does, is no step of its own for undo, and
does not come back once somebody has removed it.

A bar from before there was a whiteboard gets its island once. `board` in the settings of the bar remembers that, so taken off, it stays off.

## Lights

`core/light.rs` knows the effects and the words of the hardware, `core/light/paint.rs` what each effect looks like, and `platform/lights.rs`
speaks to the devices.

- A colour depends on nothing but the moment and the place of the lamp. Nothing is remembered from one picture to the next, so all devices show
  the same picture without talking to each other, and any effect can be tested by looking at any moment.
- What looks like chance is a number worked out from the lamp and the time. Clouds are such numbers with soft slopes between them; northern
  lights, lava and the dust of the galaxy are made of them.
- What an effect needs to know comes in a `Feel`: the bands of the sound, beats, keys, the screen, the hour, the weather. Only what is asked for
  is looked at.
- More than three flashes in a second can harm people. A test plays 20 seconds of every effect at four speeds and counts.
- For “With every key” the keyboard hook writes down when a key went down, for the last 16 of them, and only while that effect is on. The
  lights never learn which key it was, and the rings appear in places picked by chance: seen from across the room they give nothing away.
- Every driver has a thread that sleeps when nothing moves. Without music or typing it looks up a few times a second and sends nothing.
- The lamps in the settings are dots of the compositor that get a new colour 20 times a second. Nothing is painted for that, and it ends when the
  page is gone.

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so Smooth does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

## Updating

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. Smooth looks for a new version 40 seconds after it starts and every six hours, and tells about each
version once. The installed copy also brings itself up to date, if nobody has touched the computer for a while or it is locked, and nothing would be
interrupted: no game, film, music, recording or open panel. A switch in the settings turns that off. A copy that was only downloaded or built is left as it is,
and a version that has failed here once is not tried again by itself.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `smooth.exe` in this repository with a
SHA-256 sum. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. It guards against a broken download, not
against somebody who can publish releases here; that would take a signature.

A running program cannot be overwritten, but it can be renamed. So:

1. The download goes next to the program as `smooth.new.exe`, and has to answer `--version` with `Smooth x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `smooth.old.exe`, the new one to `smooth.exe`.
3. `smooth.old.exe --handover` waits for the running copy to end, starts the new one and watches it for 20 seconds. If it ends badly or has no
   windows by then, the names are changed back, the old version starts, and says what happened.
4. The new copy deletes `smooth.old.exe` once that is over.

Windows with connections stay open through all this. While one of them still runs from the old file, that file gets a name with a number.

So two things have to stay as they are, because older versions rely on them: the name of the file in a release, and the answer to `--version`.

GitHub answers “not found” for a repository that is not public. In that case Smooth asks `gh`, GitHub's own command line tool, if it is installed;
it signs in by itself, and Smooth never sees a token.

## Files

In `%LOCALAPPDATA%\Smooth` (or the folder in `SMOOTH_HOME`):

| | |
|---|---|
| `config.toml` | settings; a wrong value falls back alone, an unreadable file is kept as `config.broken.toml` |
| `connections.json` | the connections you keep, without passwords |
| `whiteboard-pages.json`, `whiteboard.json` | the pages of the whiteboard, and what it draws with |
| `whiteboard-hand.json` | what the whiteboard has learned about your handwriting; without it, it starts anew |
| `todos.json`, `events.json`, `stash.json`, `screen.json` | your data |
| `stash` | the pictures that were copied |
| `taskbar.txt` | there only while the taskbar is hidden |
| `timer.json` | there only during an update: the timer that was running |
| `update.json` | which version ran last, and which one you have been told about |
| `claude.key` | the key for the Claude API, encrypted by Windows |
| `plugins` | one folder for each plugin |
| `claude.json` | the last plan limits Claude Code reported |
| `crash.txt` | the last panic, if there was one; it is not sent anywhere |

Every file is written next to the old one and then swapped in, so a power cut leaves either the old or the new version.

## Trying things

- `smooth --try` starts beside the taskbar and takes no keys.
- `smooth --render <view> out.png [light] [pl|ru] [scale=1.5] [wall=picture.jpg]` paints one view with made-up data and no window: `bar`, `home`,
  `month`, `notes`, `start`, `search`, `clips`, `clips-pictures`, `shot`, `quick`, `wifi`, `sound`, `weather`, `switcher`, `settings-look`, `widget-ai`, `pill-timer`, `update`, `updating`, `widget-board`,
  `whiteboard-`, `whiteboard-dark`, `whiteboard-chosen`, `whiteboard-screen`, `whiteboard-maths`…
- `smooth --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `pill-volume:0.4` or `search:timer 10`. Pictures and the film are put together from these.
- `SMOOTH_HOME` is the data folder. Two copies with different folders can run at once.
- `SMOOTH_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `SMOOTH_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard.
- `cargo run -p smooth-platform --example probe -- <part>` prints what the platform layer sees.

## Left out on purpose

- An assistant to chat with: not before 1.0. It needs a renderer for answers and a good reason to be in a shell. Changing a selected text is something
  else: it begins and ends in the program one is working in.
- Plugins inside the shell: a mistake in one would take the bar along. They are programs of their own.
- FTP over TLS: whoever can choose has SFTP.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.
