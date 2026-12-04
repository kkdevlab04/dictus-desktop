# ADR 0001: 공통 Rust 엔진 분리, 화면은 플랫폼별 유지

- 상태: 제안 (Proposed)
- 날짜: 2026-12-04
- 관련: P1 스트리밍 미리보기(`docs/design/p1-streaming-preview.md`), S1 API 키 저장

## 배경

Dictus 데스크톱은 Tauri 2 구조다. 백엔드(`src-tauri/src`)는 Rust이고 화면은 React다. 아이폰 앱(`getdictus/dictus-ios`)은 SwiftUI 네이티브 앱으로 별도 저장소에 있다.

요구사항은 Windows, macOS, iPhone 지원이다. 음성 인식·구간 처리·후처리 같은 핵심 로직은 플랫폼마다 따로 만들면 동작이 어긋난다. 반면 화면은 플랫폼 관습을 따르는 편이 낫다.

## 결정

1. **공통 엔진을 Rust 라이브러리 크레이트로 분리한다.** 플랫폼 독립 로직만 담는다.
2. **화면은 플랫폼별로 둔다.**
   - 데스크톱: 당장은 Tauri + React 유지.
   - 아이폰: SwiftUI 유지. 엔진은 UniFFI 같은 바인딩으로 호출한다.
3. 화면 프레임워크를 Rust로 통일하는 작업(Slint, Dioxus 등)은 **이번 결정에서 제외한다.** 나중에 필요하면 별도 ADR로 다룬다.

## 엔진 경계

### 엔진에 들어가는 것 (플랫폼 독립)

| 모듈 (현재 위치) | 역할 |
|---|---|
| `audio_toolkit/` (`audio`, `vad`, `text`, `long_audio`) | 오디오 처리, 음성 구간 감지, 텍스트 정리 |
| `managers/transcription.rs` | 음성 인식 엔진 호출 |
| `managers/model.rs` | 모델 다운로드·관리 |
| `managers/llm.rs`, `llm_client.rs` | 후처리 LLM 호출 |
| `managers/history.rs` | 전사 기록 저장 |
| `settings.rs` | 설정 스키마와 검증 (키 저장 방식은 S1에서 바꾼다) |
| `transcription_coordinator.rs`, `actions.rs` | 녹음→인식→후처리 흐름 |

### 플랫폼 쪽에 남는 것

| 모듈 | 이유 |
|---|---|
| `clipboard.rs`, `input.rs`, `primary_selection.rs` | OS별 텍스트 삽입 |
| `shortcut/`, `signal_handle.rs` | OS별 전역 단축키 |
| `overlay.rs`, `tray.rs`, `tray_i18n.rs` | 창·트레이 UI |
| `commands/`, `lib.rs`, `main.rs`, `cli.rs` | Tauri 연결 코드 |
| `apple_intelligence.rs` | macOS 전용 |

### 경계 규칙

- 엔진은 Tauri 타입(`AppHandle` 등)을 import하지 않는다. 대신 이벤트를 콜백이나 채널로 받는다.
- 엔진은 파일 경로·설정 값을 인자로 받는다. 어디에 저장할지는 플랫폼이 정한다.
- 엔진의 공개 API는 작고 안정적으로 유지한다. 버전을 붙인다.

## 결과

- 긍정: P1 스트리밍을 엔진에 한 번 만들면 데스크톱과 아이폰이 같이 쓴다. 측정 기준도 한 곳에 모인다.
- 부담: 엔진 분리 작업이 필요하다(모듈 이동, 콜백 설계). 바로 눈에 보이는 기능은 늦어진다.
- 위험: Whisper·ONNX 등 네이티브 의존성이 iOS에서 빌드되는지 검증이 필요하다. 아이폰 마이크·키보드 확장 제약은 엔진 밖에서 해결한다.

## 다음 단계

1. 엔진 크레이트 경로와 이름 확정 (예: `dictus-engine/`, 워크스페이스 구성).
2. 가장 독립적인 `audio_toolkit`부터 옮기고 빌드·테스트 통과 확인.
3. 아이폰 빌드 가능성은 작은 프로토타입으로 먼저 확인.

## 열린 질문

- 엔진 크레이트를 이 저장소 안에 둘지, 별도 저장소로 뺄지.
- iOS에서 Whisper 계열 네이티브 의존성을 쓸 수 있는지.
