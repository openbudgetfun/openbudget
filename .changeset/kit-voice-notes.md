---
openbudget_app: feat
---

# Transcribe spoken notes on the reader backend, metered as `speech`

The web app records a note with `MediaRecorder` (WebM/Opus, MP4 or Ogg at 32 kbit/s, one minute at most) and posts it to `POST /api/reader/v1/budgets/{entity}/transcriptions`. The Kit backend checks the bearer and budget like the reader, runs its own admission lane, checks the audio's opening bytes, reserves a `speech` attempt with Dart and sends the audio to OpenAI's `gpt-transcribe`. It settles the seconds the provider reports. Dart prices speech at $0.0045 a minute, holds ten minutes per attempt and two attempts per owner, and its usage route accepts `purpose: "speech"` with `audioSeconds`. The new optional Monosecret declaration `openaiApiKey` switches transcription on; without it the route answers the new problem code `speech_unavailable`, which the app shows as speaking not being switched on. `AgentUsagePurpose` gains `speech`; its column is text, so no migration is needed. The reader client gains `transcribe`, the wire types gain `AudioType` and `Transcript`, and the app asks for a separate yes on each device before the first recording is sent.
