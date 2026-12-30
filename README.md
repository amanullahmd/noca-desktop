# NOCA Desktop

[![CI](https://github.com/amanullahmd/noca-desktop/actions/workflows/ci.yml/badge.svg)](https://github.com/amanullahmd/noca-desktop/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-Apache--2.0-blue)](LICENSE)

Say "Hey Noca" and an AI does the task on a computer: it opens programs, uses web pages, types and runs commands. You watch it live and can stop it at any time.

This is a Windows app around [NVIDIA NOCA](https://github.com/NVIDIA/NOCA), the open computer agent from NVIDIA Labs. It is an independent project, not made or supported by NVIDIA.

![NOCA Desktop with the live screen on the right](docs/screenshot.png)

## What it can do

- **Three places to work.** Its own Linux desktop on your server, the same desktop in Docker on your laptop, or your real Windows with your own programs.
- **Voice.** The wake word is recognised on your laptop. Your command is then turned into text by NVIDIA Parakeet on your server, or by Whisper on your laptop.
- **Any model.** Claude, NVIDIA, or another service with an OpenAI-compatible API. You can switch with one click, even while a task is running.
- **Asks first.** Looking, scrolling, opening pages and opening programs run right away. Clicks, typing and other commands need your yes, once or for the whole task.
- **Stop.** A button that is always visible, or "Hey Noca, stop".

## Install

You need Windows 11, [Docker Desktop](https://www.docker.com/products/docker-desktop/), Python 3.12 or newer and Google Chrome.

**Ready-made app:** download the zip from [Releases](https://github.com/amanullahmd/noca-desktop/releases), unpack it, and run this in its folder:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\setup.ps1
```

**From the source code:** you also need [Rust](https://rustup.rs).

```powershell
git clone https://github.com/amanullahmd/noca-desktop.git
cd noca-desktop
powershell -ExecutionPolicy Bypass -File scripts\setup.ps1
```

The script downloads NVIDIA's controllers, checks their checksums, creates your own passwords and, for a git clone, builds the app.

Then save an API key as a Windows user variable, for example `ANTHROPIC_API_KEY` or `NVIDIA_API_KEY`: search for "environment variables" in the Start menu. Open NOCA from the Start menu.

### Use your own server

The server needs Docker and SSH access with a key.

```powershell
powershell -ExecutionPolicy Bypass -File server\deploy.ps1 -SshHost my-server
```

Then set `ssh_host` in `settings.json`. All services listen only on the server itself, and the app reaches them through SSH.

## Settings

| File | What it holds |
|---|---|
| `providers.json` | AI services and models. Keys come from a Windows variable (`key_env`) or a file (`key_file` with `key_prefix`). |
| `settings.json` | Where NOCA works, and the server's SSH name and folder. |

`setup.ps1` creates both from the example files. Git ignores them, together with `secrets/`.

## Safety

- **"My Windows" controls your real computer.** Use it with programs and accounts you can trust it with, and read what it asks.
- **Bypass switches all questions off.** A misheard command or a bad web page could then delete or send something. It is off each time the app starts.
- **Screenshots go to the AI service you choose.** Do not open private things while a task is running.
- **Controllers in "My Windows".** NVIDIA's browser and terminal controllers listen on all network addresses. They need an access token, and Windows Firewall blocks them from outside. If Windows asks whether to allow access, press Cancel.

The rules for what runs without a question are in [`agent/rules.py`](agent/rules.py), with tests next to it.

## How it is built

```text
app/       Windows app: Rust and Tauri, plain HTML, CSS and JavaScript
agent/     Starts NVIDIA's agent once and keeps it ready; the ask-first rules
desktop/   Linux desktop that NOCA controls
speech/    Speech to text with NVIDIA Parakeet
voice.py   Microphone and wake word on the laptop
windows/   Settings for "My Windows"
server/    Run it on your own server
scripts/   Setup
```

NVIDIA's agent takes about 8 seconds to start for every single step. `agent/warm.py` loads it once, so a step now starts in about 0.1 seconds. Most of the remaining time is the AI model thinking: opening a page and reading it takes about 13 to 20 seconds.

## Development

```powershell
python -m pytest agent
node --test app/ui/rules.test.js
cargo clippy --manifest-path app/Cargo.toml -- -D warnings
```

Every push runs these checks, builds the Windows app and scans the full history for keys. A tag such as `v0.1.0` publishes a release.

## Known limits

- Windows only. Wake words are "Hey Noca" and "Hi Noca".
- Parakeet knows 25 European languages. Bangla uses Whisper on the laptop, which is slower.
- NOCA itself is an early research release (v0.0.2) and makes mistakes.

## License

[Apache 2.0](LICENSE). NVIDIA NOCA is also Apache 2.0 and is downloaded from its official release, not included here. The Parakeet speech model is CC BY 4.0 by NVIDIA. NVIDIA is a trademark of NVIDIA Corporation.
