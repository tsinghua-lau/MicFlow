# AGENTS.md

This file provides guidance to Codex (Codex.ai/code) when working with code in this repository.

## Project Overview

MicFlow is a macOS global push-to-talk voice input tool that uses Volcano Engine's ASR service. Users hold Alt+Space to record speech, which gets transcribed and automatically inserted into any application.

**Tech Stack:**
- Frontend: Vue 3 + TypeScript + Vite + Tailwind CSS
- Backend: Rust + Tauri 2
- Audio: CPAL for capture, WebSocket to Volcano Engine ASR
- macOS: Cocoa/ObjC for keyboard simulation and system integration

## Build Commands

```bash
# Install dependencies
npm install

# Development (frontend + Tauri window)
npm run tauri dev

# Frontend only (Vite dev server on port 5173)
npm run dev

# Production build
npm run build

# Type checking
vue-tsc --noEmit

# Rust tests (from src-tauri/)
cargo test

# Rust check (from src-tauri/)
cargo check
```

## Architecture

### Core Workflow (Push-to-Talk)
1. `rdev` detects Alt+Space press → `PushToTalkOrchestrator` starts session
2. Floating window appears, `AudioRecorder` (CPAL) captures audio at 16kHz
3. `AsrService` streams audio via WebSocket to Volcano Engine
4. Transcription results displayed in real-time
5. On key release: stop recording, wait for final result, auto-insert text via keyboard simulation

### Key Backend Services (`src-tauri/src/services/`)
- `push_to_talk/orchestrator.rs` - Coordinates entire voice-input flow
- `asr/service.rs` - ASR state machine (Idle→Connecting→Listening→Processing→Done)
- `asr/volcengine.rs` - Volcano Engine WebSocket protocol (gzip-compressed)
- `audio/recorder.rs` - CPAL audio capture (1600 samples @ 16kHz per frame)
- `text_input/inserter.rs` - Keyboard simulation for text insertion

### Frontend Structure (`src/`)
- `FloatingApp.vue` + `components/TranscriptionWindow.vue` - Real-time transcription display
- `App.vue` - Settings UI (hidden main window)
- `lib/tauri-events.ts` - Tauri IPC wrapper for commands and events
- `composables/useHotkey.ts`, `useAsrStatus.ts` - State management

### Tauri IPC
**Commands:** `start_asr`, `stop_asr`, `get_asr_status`, `get_asr_config`, `set_asr_config`, `check_permissions`, `request_permission`, `get_settings`, `save_settings`

**Events:** `asr:status`, `asr:result`, `asr:error`, `hotkey:pressed`, `hotkey:released`

## Configuration

Environment variables (`.env` file in `src-tauri/`):
```
VOLCENGINE_APP_ID=your_app_id
VOLCENGINE_ACCESS_TOKEN=your_access_token
VOLCENGINE_RESOURCE_ID=volc.bigasr.sauc.duration
```

Settings are also persisted to JSON in the user's app data directory and override env vars.

## Patterns

- Thread safety: `Arc<Mutex<T>>` for shared state, `Arc<TokioMutex<T>>` for async services
- Commands return `Result<T, String>` for Tauri serialization
- Events emitted via `app_handle.emit()` to all frontend listeners
- Global state in `state/app_state.rs` registered via `app.manage()`

## macOS Requirements

- Microphone permission (for audio capture)
- Accessibility permission (for keyboard simulation)
- Entitlements defined in `src-tauri/entitlements.plist`
