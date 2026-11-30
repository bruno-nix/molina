# Molina

A fast, simple study tracker for Linux, written in Rust.

Molina remembers where you stopped in every book or website, times your study
sessions, keeps your daily streak, gives you small practice projects, reviews
them from your GitHub repo, and exports Excel and PDF reports.

Works on Fedora and other Linux distributions. No account, no internet needed
(except to review your GitHub project). Your data stays on your computer.

## What it does

Molina has a sidebar with these pages (in a small window the sidebar hides behind a menu button):

| Page | What you do there |
| --- | --- |
| **Dashboard** | Today's minutes vs your goal, streak, passed projects, a weekly chart, what is coming up, and a Start studying button |
| **Library** | Add books, PDFs and links (choose a file, drag it in, or paste a link). **Study** starts a timer and remembers where you stopped. Save screenshot or video proof |
| **Calendar** | Your plan. A week of columns in a wide window, coloured day cards in a narrow one. Shows your events, linked calendars, study sessions, projects and reviews |
| **Practice** | **New project** gives you a small project for the language you study. Build it, then press **Review** |
| **Progress** | 14-day chart with your goal line and time per source |
| **Reports** | Topics you keep failing, typed vs pasted code (VS Code extension), a **repo map** of any public GitHub repo, **Excel** and **PDF** exports |
| **Settings** | Practice repo or folder, daily goal, reminders, calendars |
| **Help** | What everything does, how to link Google or Outlook, privacy |

## First run (nothing is decided for you)

1. **Where to keep your data**: your database, proofs and reports. Pick the default, Documents, or any folder.
2. A short guide asks for: your **GitHub username** and the name of **your own practice repo** (you create it, public),
   or a **local folder** instead; your **daily goal** and **reminder time**; what Molina uses
   (notifications, files you choose, network for GitHub and calendar links; never the microphone or camera); and an optional **calendar link**.
3. Everything can be changed later in Settings. Run the guide again from Help.

## Install

### Fedora: run from source (easiest)

```bash
sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel git rust cargo
git clone https://github.com/bruno-nix/molina.git
cd molina
cargo run --release
```

You need Rust 1.85 or newer. Check with `rustc --version`.
If it is older, install Rust with `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`.

### Other install methods

These scripts are in `packaging/`. Read the comment at the top of each file.

```bash
packaging/build-rpm.sh        # Fedora .rpm  -> ~/rpmbuild/RPMS/
packaging/build-appimage.sh   # AppImage     -> build-appimage/
```

Flatpak: follow the steps at the top of `packaging/io.github.brunonix.Molina.yml`.

## Using it day to day

1. **Library > +** : add what you study. Press the folder button to choose a file,
   drag a file onto the dialog, or paste a web link. The title fills in from the file name.
2. Press **Study**, then **Start**. When you stop, type where you are
   (for example "Chapter 3, page 41") and press **Finish**.
   Next time you press Study, that position is waiting for you.
3. **Practice > New project**. Molina picks a project for the language of the
   source you studied last, and tells you the exact folder name to use.
4. Create ONE public GitHub repo (the name you chose in setup). Every project goes in
   its own folder inside it. Commit and push each project. (Or use a local folder.)
5. Press **Review**.
   Molina downloads your repo, checks the folder and the code, runs the
   project, and tells you what is right or wrong.
6. **Reports** shows weak topics (failed reviews). Study them again.

### How a review works (and its limits)

Molina checks that:
- your repo and the project folder exist,
- your code uses the things the brief asks for (for example `fn add`),
- the project runs without errors,
- the output contains the expected text.

It does **not** prove your code is correct for every input, and it cannot prove
you wrote it yourself. For that, use the VS Code extension below.

### Reports

- **Excel** (`.xlsx`): Summary, Sessions, Sources, Assignments, Weak topics, Code check.
- **PDF**: a short readable summary with your streak, sources and topics to review.

## Reminders and notifications

Settings > Reminders and notifications: pick a time (default 20:00). If you have not reached your daily
goal by then, Molina sends one notification per day. It also tells you when you reach the goal.
Notifications work best once Molina is installed as an app (the `.desktop` file).

## Calendars (Google, Outlook ...)

Settings > Calendars. Paste the **ICS link** of your calendar, or import an `.ics` file.
- Google Calendar: Settings > your calendar > Integrate calendar > *Secret address in iCal format*.
- Outlook: Settings > Calendar > Shared calendars > Publish a calendar > *ICS link*.

Linked calendars refresh every 30 minutes. Simple daily and weekly repeats are supported.
Not supported yet: signing in with Google or Microsoft, reading the system calendar, monthly or yearly repeats.

## Repo map

Reports > Repo map: type `owner/repo` (for example `your-name/your-practice-repo`) and press **Map repo**.
Molina downloads it in the background and shows the folder structure. **Copy Mermaid** copies a
diagram you can paste into a README, and GitHub draws it. Idea from [OpenFlowKit](https://github.com/openflowkit/openflowkit).

## VS Code extension

The companion extension (project `molina-vscode`) watches how you write code in
VS Code, shows a dashboard in the side bar, and sends a report to Molina. Lines you typed are green, lines that were
pasted or inserted by a tool are red. Molina shows the totals in the Reports tab
and adds a note to project reviews.

Reports are small JSON files dropped into `~/.local/share/molina/inbox`.
Molina reads them every 20 seconds.

## Where your data lives

| What | Where |
| --- | --- |
| Chosen data folder | `~/.config/molina/config` (one line: `data_dir=...`) |
| Database | `<data folder>/molina.db` |
| Summary for the extension | `<data folder>/state.json` |
| Proof screenshots/videos | `<data folder>/proofs/` |
| Extension reports | `<data folder>/inbox/` |

Delete the data folder (and `~/.config/molina`) to erase everything.

## Project layout (for learning)

See `docs/LEARNING.md` for a guided tour of the code. Every file starts with a
comment that explains what it does.

```
src/main.rs         start of the program
src/db.rs           SQLite database and tables
src/sources.rs      books, PDFs, links
src/progress.rs     where you stopped
src/sessions.rs     timers and streaks
src/proofs.rs       screenshots and videos
src/assignments.rs  practice projects and weak topics
src/reviewer.rs     GitHub review
src/inbox.rs        reports from VS Code
src/reports.rs      Excel and PDF reports
src/config.rs       where the data folder is
src/calendar.rs     events from every source
src/ics.rs          reads .ics calendar files
src/dates.rs        calendar maths
src/icons.rs        line icon set
src/state.rs        summary file for the extension
src/reminders.rs    when to remind you
src/repomap.rs      structure of a GitHub repo
src/pdf.rs          tiny PDF writer
src/hub.rs          shares data between screens
src/ui/             everything you see
```

## Develop

```bash
cargo test    # run the tests
cargo run     # start the app
```

## License

MIT. See `LICENSE`.
