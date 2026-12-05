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
| **Library** | Add books, PDFs and links (choose a file, drag it in, or paste a link). **Study > Open and start** asks how to open it: **Molina's own viewer** (PDF and text files; it saves your page by itself and keeps the timer) or **another app**. Websites open in your browser. You can remember your choice. Save screenshot or video proof |
| **Chat** | Talk to free hosted AI models (nothing runs on your laptop). Pick a category (Study, Coding, Chat, Images) and a model, attach text, PDF or image files, choose a skill, keep memory. Shows what is left today. If a model runs out, the chat **continues with the next AI** and keeps the whole conversation |
| **Learn** | StudyFetch-style tools, free: **flashcards** with spaced repetition (SM-2), **quizzes**, **notes**, and an optional **AI helper** that runs on your own computer (Ollama) to make cards, summarize notes and answer questions. Import and export Anki or Quizlet text |
| **Calendar** | Your plan, organised like Notion: **Week**, **Month** and **Board** (To do / Doing / Done) views. Events have a type, status and notes. Shows linked calendars, study sessions, projects and reviews. Narrow windows show coloured day cards |
| **Practice** | **New project** gives you a small project for the language you study. Build it, then press **Review** |
| **Progress** | 14-day chart with your goal line and time per source |
| **Reports** | Topics you keep failing, typed vs pasted code (VS Code extension), report integrity, a **repo map** of any public GitHub repo, and exports: **PDF**, **JSON**, **SQL** (signed) and **Excel** |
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
sudo dnf install -y gcc pkgconf-pkg-config gtk4-devel libadwaita-devel poppler-glib-devel libsecret git rust cargo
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

## AI providers (free, hosted, with API keys)

Settings > AI providers. Paste a free key for any of: Groq, Google AI Studio (Gemini), Cerebras, OpenRouter (free models), Mistral, Hugging Face, SambaNova, Cohere. You can also add any OpenAI-compatible address (mark it Unlimited only if that is true, for example your own server).
- Keys go in your **system keyring** (through `secret-tool`, from the `libsecret` package) or, if there is none, a private file (`~/.config/molina/secrets`, mode 600). They never go in the database, reports or `state.json`.
- Molina counts today's use per provider and shows what is left (the provider's own numbers when it sends them, otherwise an estimate).
- **No hosted AI is truly unlimited for free.** Free tiers have daily limits and they change. That is why Molina continues with the next AI when one runs out. Edit the order in Settings.
- Not done yet: speech, image or video generation, music, translation, and connecting to apps like Figma. The provider list is built so they can be added.
- Learn (cards from notes, summaries) and the viewer's "Ask AI" use the same providers.

## Reading inside Molina

Molina's viewer opens PDFs (and text or code files). It saves "Page 12 of 300" as you read, opens on that page next time, keeps the study timer while it is open, supports keys, buttons and touch swipes, and has **Ask AI** for the page you are on (sent only when you press it). An in-app web page viewer is not built yet.

## Layout

Settings > Layout and reading > **Menu position**: side bar on the left, or a bar at the top (more room for content, big touch-friendly buttons).

## Security

See `SECURITY.md`. In short: keys are kept in the keyring or a private file and only sent over HTTPS to the provider you choose; your data folder, database and keys are readable only by you; downloads (calendars) are limited in size and scheme; project folder names cannot escape their folder; secrets are never committed (`.gitignore`).

## Signed reports (tamper-evident)

PDF, JSON and SQL exports are **signed**. Each one carries a SHA-256 fingerprint and an HMAC signature made with a secret key in `<data folder>/keys/report.key`.
- Change even one letter of a JSON or SQL report and **Reports > Verify a report** says MODIFIED.
- The PDF prints its **Report ID** (the fingerprint) and is saved with a signed JSON copy next to it. A warning line appears on the PDF if any report from the VS Code extension was modified.
- Reports from the extension are checked when they arrive. Modified or unsigned ones are flagged in Reports and in the Excel "Integrity" sheet.
- Each report stores the previous report's hash, so removed or reordered reports can be noticed.

Honest limit: anyone who has the key file (anyone with access to your computer) could re-sign a changed report. This catches edits, it is not an unbreakable seal. For a date nobody can change, publish a report's hash (for example in a GitHub commit). Excel files cannot be signed.

## Learn: free StudyFetch-style tools

Researched: StudyFetch, Quizlet, Anki, Knowt, RemNote. Molina keeps the useful, free parts: flashcards with spaced repetition,
quizzes, notes per source, and AI help through the free hosted providers above (set a key in Settings first). Everything else works without any AI. AI can make mistakes: read the cards it makes.

## Not done yet

- Reading websites **inside** Molina and tracking which page you are on in a browser (needs WebKitGTK or a browser extension). Websites open in your browser for now; PDFs and text files have the built-in viewer.
- Signing in with Google or Microsoft, reading the system calendar.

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
src/reports.rs      Excel, PDF, JSON and SQL reports
src/integrity.rs    signatures that detect edited reports
src/cards.rs        flashcards and spaced repetition
src/notes.rs        notes per source
src/ai.rs           prompts for the AI helpers
src/aihub.rs        AI providers, usage, fallback, HTTPS calls
src/ai_providers.rs the built-in provider list
src/chats.rs        saved chats, skills and memory
src/secrets.rs      where API keys are kept
src/ui/viewer.rs    the PDF and text viewer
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
