# Brik AI

A free AI development app for Roblox creators. Chat with Gemini about your Luau and your game, add files for context, and keep your chats and memory on your own computer. You bring your own Gemini API key.

Built with Rust and [Tauri 2](https://tauri.app). The interface is React, TypeScript and Tailwind, matching the Brik AI landing page.

## What it does today

- Asks for a Google Gemini API key on first launch, checks it with Google, and saves it **inside your computer** (never in cloud storage).
- Chat with streaming replies. Choose the model and the effort (thinking level) per chat.
- Add text, code, image and PDF files to a chat. They are sent to the model as context.
- Previous chats, saved locally. Search them from the sidebar.
- Memory: notes that persist across every chat and are sent with each message. Add them in Memory, or save a message with the bookmark button.
- **Brik Studio** in the sidebar: chat with an agent that can read your open Roblox Studio project and change your scripts, one approved change at a time. See below.
- A disabled **Work** mode next to Chat, reserved for later.

Not built yet: Work mode (longer autonomous runs) and anything beyond scripts, such as editing parts, properties or UI. Plain chats cannot touch Studio. Only Brik Studio chats can.

## Where your data lives

Everything is stored in the app's data folder on your computer, for example `~/.local/share/io.github.heykodex.brikai` on Linux. Settings → Where your data lives shows the exact path.

| File | Contents |
| --- | --- |
| `api_key` | Only used if your system's secure store isn't available (mode `0600` on macOS and Linux). Normally this file does not exist. |
| `chats/<id>.json` | One chat: messages and attached files |
| `memory.json` | Your memory notes |
| `settings.json` | Last model and effort |

**About the key:** it is kept in your operating system's secure store: Windows Credential Manager, the macOS Keychain, or the Secret Service keyring on Linux (GNOME Keyring, KWallet). If that isn't available, for example on a Linux desktop with no keyring running, Brik AI falls back to a private file (`api_key`, mode `0600`) and says so in Settings. A key left in the file by an earlier version is moved into the secure store the next time the app starts, and the file is overwritten and deleted. The key is read in Rust, never handed to the web view, and sent only to `generativelanguage.googleapis.com` in a request header. **Reset API key** in Settings removes it from the secure store and overwrites and deletes any file. If you see usage you don't recognise, reset the key here and delete or regenerate it in Google AI Studio.

Limits: the secure store protects the key from other users and from reading the disk offline, but code running as you can usually still ask it for the key. There is no passphrase lock yet. Tests use a mock backend, so the real Windows, macOS and Linux stores are not tested automatically.

Your messages and attached files go to Google when you chat. Google's terms for the Gemini API apply to them.

## Roblox Studio connection (Brik Connector)

Brik Connector is a small Studio plugin that links Roblox Studio to this app. It shows status and asks for permission, and it carries out the reads and edits the agent asks for. You always prompt from the app: the plugin has no prompt box.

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

## Brik Studio

Open **Brik Studio** in the sidebar (after installing and connecting Brik Connector, above) and describe what you want. The agent can:

- look through your project (`list_tree`), read a script (`read_script`), search every script (`search_scripts`) and see what you have selected (`get_selection`). None of these change anything;
- edit an existing script (`update_script`) or create a new one (`create_script`).

**Every change needs your permission.** The app shows the script and a diff of exactly what will change, and Studio shows the same request. Either one can allow or deny it, and the first answer wins. Nothing is sent to Studio until someone allows it, and a request nobody answers within five minutes is withdrawn. The app enforces this in the bridge, so the model cannot skip it.

**Safety checks**

- The agent must read a script before editing it. The edit carries the hash of what it read, and Studio refuses it if the script has changed since, so it can never overwrite work you did in the meantime.
- Each applied change is one step in Studio's undo history. Press Ctrl+Z once to take it back.
- If you decline a change, the agent is told not to retry it.
- Edits replace the whole script, so large scripts mean large replies. Scripts over 300,000 characters can't be read.
- Brik Studio chats are kept in your chat list with a small mark. Plain chats never get these tools.
- Scripts and the files the agent reads are sent to Google as part of the chat, like any other message.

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
- **Brik Studio's tool use has never run end to end.** The pieces are tested separately against fakes (the agent loop against a mock Gemini server, the bridge over real HTTP, the plugin's tools against a fake DataModel), but never together, against real Studio, or against live Gemini function calling. In particular, how `ScriptEditorService`, undo recording and an open script editor behave in Studio, and how Gemini 3 models handle the tool turns, are unverified.
- Brik can only read and write scripts. Instances other than scripts can be listed but not changed.
- If two objects share a name, or a name contains `/`, the agent can see them but can't open or edit them.
- The web app kind is reserved in the protocol. Only the desktop app is implemented.
- CI downloads the latest Luau release for the plugin tests, so a Luau update could break them until the plugin is adjusted.
- No installers are signed or published for the time being.
