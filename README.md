# Brik AI

A free AI development app for Roblox creators. Chat with Gemini about your Luau and your game, add files for context, and keep your chats and memory on your own computer. You bring your own Gemini API key.

Built with Rust and [Tauri 2](https://tauri.app). The interface is React, TypeScript and Tailwind, matching the Brik AI landing page.

## What it does today

- Asks for a Google Gemini API key on first launch, checks it with Google, and saves it **inside your computer** (never in cloud storage).
- Chat with streaming replies. Choose the model and the effort (thinking level) per chat.
- Add text, code, image and PDF files to a chat. They are sent to the model as context.
- Previous chats, saved locally. Search them from the sidebar.
- Memory: notes that persist across every chat and are sent with each message. Add them in Memory, or save a message with the bookmark button.
- **Brik Studio** in the sidebar shows what the Roblox Studio integration will do. It is marked Coming Soon.
- A disabled **Work** mode next to Chat, reserved for later.

Not built yet: the Roblox Studio plugin, Work mode, and direct editing of Studio projects. The model can only give you code to paste.

## Where your data lives

Everything is stored in the app's data folder on your computer, for example `~/.local/share/io.github.heykodex.brikai` on Linux. Settings → Where your data lives shows the exact path.

| File | Contents |
| --- | --- |
| `api_key` | Your Gemini key, written with mode `0600` (readable only by your user) on macOS and Linux |
| `chats/<id>.json` | One chat: messages and attached files |
| `memory.json` | Your memory notes |
| `settings.json` | Last model and effort |

**About the key:** it is stored as a plain file. It is not encrypted and it is not in the operating system's keychain. Anyone who can read your user's files can read it. The key is read in Rust, never handed to the web view, and sent only to `generativelanguage.googleapis.com` in a request header. **Reset API key** in Settings overwrites the file and deletes it. If you see usage you don't recognise, reset the key here and delete or regenerate it in Google AI Studio.

Your messages and attached files go to Google when you chat. Google's terms for the Gemini API apply to them.

## Develop

Requirements: Node 20.19 or newer, Rust stable, and the [Tauri system dependencies](https://tauri.app/start/prerequisites/) (on Linux: webkit2gtk 4.1 and GTK 3).

```sh
npm ci
npm run tauri dev      # desktop app with hot reload
npm run tauri build    # installers in src-tauri/target/release/bundle
```

Tests:

```sh
cargo test -p brikai-core   # storage, key handling, Gemini client, chat flow (mock server)
npm test                    # interface tests
```

`npm run dev` serves the interface in a plain browser with an in-memory preview backend (any key of 8 or more characters is accepted, replies are canned). Add `#demo` to the address for a sample conversation. The preview never contacts Google and is only for design work and tests.

## Layout

```
crates/brikai-core/   storage, Gemini client, chat engine (all logic and tests)
src-tauri/            thin Tauri shell: commands that call brikai-core
src/                  React interface (api/ has the desktop and preview backends)
```

## Honest status

- `brikai-core` is tested against a mock Gemini server. **It has not been run against the live Gemini API**, so request details for newer models are unverified. In particular, effort maps to `thinkingBudget` for Gemini 2.5 models and to `thinkingLevel` (low or high) for Gemini 3 models, and models outside those families get no thinking setting.
- The model list comes from Google, filtered to Gemini chat models. If a model in the list rejects requests, pick another.
- The Tauri shell and the full desktop build are compiled in CI (Linux, Windows, macOS). They were not compiled or launched in the environment where this code was written, so expect to fix small things on first run.
- No installers are signed or published.
