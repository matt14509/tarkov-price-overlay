# Tarkov Price Overlay — EFT 시세 오버레이

Escape from Tarkov 게임 화면의 아이템 툴팁을 F2 전역 핫키로 캡처·OCR 해 플리마켓/상인 시세를 투명 오버레이 카드로 보여주는 Windows 데스크톱 앱.
**운영 중** — 최신 릴리즈 v1.2.1, 언어 ko/en/ru, 커뮤니티 배포 + 인앱 자동업데이트.

## 아키텍처

- `src/` — HTML/CSS/JavaScript UI (오버레이 카드·설정·피드백 패널). i18n: `src/i18n.js`
- `web-ui/` — Rust/Yew/WebAssembly UI 및 계산 로직
- `src-tauri/` — Tauri 2 셸: 투명 always-on-top 윈도우, 전역 핫키, 사이드카 관리, 업데이터
- `native-core/` — Rust 사이드카 로컬 서버(Axum), Win32 캡처, ONNX Runtime OCR, json.tarkov.dev 시세
- 랜딩·탈콥 가이드(tarkov.aquapado.com)와 그 생성기·배포 스크립트는 **별도 비공개 저장소** `C:\project\tarkov-site` 로 분리됨(2026-11-06). 사용법은 그 폴더의 README.md
- 텔레메트리·인앱 피드백 → api.aquapado.com(Neon). 분석·triage는 user-level 스킬 **`/통계`, `/피드백`** 사용 (토큰이 그쪽에 있음 — 이 공개 레포에 토큰 금지)

## 브랜치·릴리즈 정책 (절대 규칙)

- **dev** = 작업·로컬 테스트 라인. 모든 커밋은 dev에. **master** = 릴리즈 라인 — 직접 커밋 금지.
- push·릴리즈는 사용자가 명시 요청할 때만. 릴리즈 전체 절차는 user-level 스킬 **`/릴리즈`** 를 따른다.
- `scripts/release.ps1`이 릴리즈를 전부 자동화: 2파일 버전 일치 검증 → 전체 빌드 → dev push → master 머지·태그 → PUBLIC 배포 레포 `pado8/tarkov-price-overlay-releases`에 GitHub Release.
- 버전 범프는 2파일 동시: `src-tauri/Cargo.toml` / `src-tauri/tauri.conf.json` — 하나라도 빠지면 release.ps1이 거부한다.

## 명령

| 목적 | 명령 |
|---|---|
| 브라우저 UI 테스트 | `scripts\build-web-ui.ps1` 후 `scripts\test-web-ui.ps1` |
| Rust 체크 | `src-tauri`에서 `cargo check` |
| 전체 빌드 | `powershell -ExecutionPolicy Bypass -File scripts\build.ps1` (Rust 사이드카 + Tauri + 포터블 ZIP) |
| 빠른 빌드 | `scripts\build-quick.ps1` (ZIP 없이 빌드) |
| 로컬 실행 테스트 | 빌드 후 `scripts\run-local.ps1` — 로컬 빌드 실행 |
| 포터블 ZIP | `scripts\portable.ps1` |

## 함정 (위반하면 실제로 깨진다)

- **Tauri 2 `resources`**: `**/*` 글로브 + 매핑은 하위 폴더를 평탄화한다 → 디렉터리 자체를 매핑할 것.
- **게임 화면은 직접 볼 수 없다** → "고쳤다" 단정 금지. 빌드 + 코드 경로 + 로그로만 검증하고, 인게임 검증은 사용자 몫임을 항상 명시.
- **README 3종 동기화**: 릴리즈 때 이 레포 `README.md`(ko/en 내역) + PUBLIC 배포 레포 README + `scripts/portable-readme.txt`를 함께 갱신. 랜딩 JSON-LD `softwareVersion`(이제 `C:\project\tarkov-site\landing`, 커밋도 그 저장소)도 새 버전으로.
- `marketing-plans/` `community-posts/`는 gitignore된 로컬 초안 — 커밋 시도 금지.
