# Security

What Molina does to keep your data safe, and what it cannot do.

## What is protected
- **API keys** are saved in the system keyring (or a private file, mode 600, outside your data folder), used only in an HTTPS `Authorization` header, never written to the database, reports, `state.json`, logs or error messages. Keys are only sent over `https://` (plain `http://` only to your own computer).
- **Your files** are never uploaded automatically. Chat, Learn and the viewer send only what you attach or press Ask for.
- **Reports** hold file paths and line numbers only, never code. They are signed so edits are detected.
- **Your data folder, database and keys** are readable only by you (folder mode 700, files mode 600).
- **Downloads** (calendar links) are limited to http(s), 5 MB and 25 seconds. Keys are never sent over plain http except to your own computer.
- **Project folder names** cannot contain `..` or slashes, so reviews cannot leave their folder.

## What it cannot do
- Anyone who can read your computer's files and your keyring file can also read your keys and the report-signing key. Use a screen lock and disk encryption.
- A signed report proves it was not edited **without the key**. Someone holding the key can re-sign it.
- Free AI providers see the text you send them. Do not send secrets (passwords, tokens) in code you ask about.

## Good habits
- Never commit `.env`, keys or `report.key` (the `.gitignore` already blocks them).
- If a key leaks, remove it here and create a new one on the provider's site.

## Reporting a problem
Open a private security advisory on the GitHub repository, or a normal issue without details if you cannot.
