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

## Roblox Studio connection (Brik Connector)

Brik Connector is a small Studio plugin that links Roblox Studio to this app. It is a connector only: it shows status and asks for permission. You still prompt from the app, and the plugin has no prompt box. Direct script editing (Brik Studio) comes later.

**Install**

1. Copy `plugin/dist/BrikConnector.plugin.lua` into Studio's Plugins folder (Plugins tab, then Plugins Folder).
2. Restart Studio, open **Brik Connector** from the Plugins tab, and click **Connect**.
3. When Studio asks to allow HTTP requests to `localhost`, allow it.
4. Brik AI shows a four-digit code and the place name. Check that Studio shows the same code, then approve.

**What you see**

- In Studio: an **Agent** card (agent, model, state, file being edited, files edited so far) and a separate **Connection** card (status, connection type, connected app, connection ID, time elapsed, latency, place, plugin version).
- In the app: **Roblox Studio** in the sidebar shows the state and opens the connection details, where you can disconnect.
- Permission requests appear in both places at once. Either one can answer, and the first answer wins.

**Security**

- The app listens on `127.0.0.1` only (ports 38917 to 38926), never on the network.
- It rejects any request that carries an `Origin` header (so web pages can't use it) or an unexpected `Host` header.
- Pairing needs you to approve a matching code in the app. Studio never starts pairing by itself after the first time, and only reconnects if it was paired before.
- Sessions are held in memory. If you quit Brik AI, click Connect in Studio again.
- Only one Studio is connected at a time. A newly approved one replaces the old one.

**Build and test the plugin**

```sh
python3 plugin/build.py            # rebuild plugin/dist/BrikConnector.plugin.lua from plugin/src
python3 plugin/build.py --check    # fail if the bundle is out of date
luau plugin/tests/run.luau         # plugin tests (needs the Luau command-line tools)
cargo test -p brikai-bridge        # the app side of the connection
```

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
cargo test -p brikai-bridge # Studio connection: pairing, permissions, status, security checks
npm test                    # interface tests
```

`npm run dev` serves the interface in a plain browser with an in-memory preview backend (any key of 8 or more characters is accepted, replies are canned). Add `#demo` to the address for a sample conversation. The preview never contacts Google and is only for design work and tests.

## Layout

```
crates/brikai-core/   storage, Gemini client, chat engine (all logic and tests)
crates/brikai-bridge/ local server the Studio plugin talks to (pairing, status, permissions)
plugin/               Brik Connector for Roblox Studio (Luau source, tests, bundled plugin)
src-tauri/            thin Tauri shell: commands that call brikai-core
src/                  React interface (api/ has the desktop and preview backends)
```

## Honest status

- The model list comes from Google, filtered to Gemini chat models. If a model in the list rejects requests, pick another.
- The Tauri shell and the full desktop build are compiled in CI (Linux, Windows, macOS). They were not compiled or launched in the environment where this code was written, so expect to fix small things on first run.
- **Brik Connector has never run in real Roblox Studio.** The bridge is tested over real HTTP and the plugin's logic is tested with a fake Roblox environment, but the interface (fonts, layout), the dock widget and the localhost permission prompt are unverified. Expect small fixes on first run.
- The agent card shows the agent, model and state from the app. File edit counts stay at zero until Brik Studio can edit scripts.
- The web app kind is reserved in the protocol. Only the desktop app is implemented.
- CI downloads the latest Luau release for the plugin tests, so a Luau update could break them until the plugin is adjusted.
- No installers are signed or published for the time being.
