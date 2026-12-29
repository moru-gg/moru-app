# Changelog

이 프로젝트의 주요 변경 사항을 기록합니다.

## [3.0.0-beta.1] — 2027-01-02

모루 3의 첫 베타 버전입니다. Windows만 지원합니다.

### 런처
- Microsoft 계정으로 로그인하여 게임 실행, 공식 런처로 실행
- CurseForge, Modrinth App, Prism Launcher, MultiMC, FTB App, ATLauncher, GDLauncher의 모드팩 실행
- Modrinth 모드팩 검색, 다운로드
- Forge, NeoForge, Fabric, Quilt, Java 자동 설치
- 모드 추가, 업데이트, 끄기, 모드팩 버전 변경, 월드 백업
- 모드팩 만들기, 가져오기, 내보내기

### 번역
- 하드코딩된 텍스트 번역, 망치 모드 포함
- 맵 번역을 원본 월드에 적용, 되돌리기
- 언어별 폴더를 사용하는 안내서 (Immersive Engineering, Ice and Fire, Alex's Mobs, OpenComputers)
- 메인 화면의 노란색 문구
- 모드가 화면에 표시하는 텍스트 파일(할 일 목록, 로딩 팁)과 모드 전용 데이터 파일
- 같은 버전의 번역이 moru.gg에 있으면 원문이 같은 줄은 그대로 사용, 나머지만 번역
- 다른 사람의 번역을 바탕으로 한 번역을 등록할 때 바탕 번역 표시

### 변경
- 번역을 moru.gg에 등록하기 전에 확인
- 화면을 새로 작성. 한국어, 영어 지원

### 수정
- 버전 이름에 문자가 있는 모드팩(`1.8.1-CF` 등)의 이전 버전 번역을 찾지 못하는 문제
- Modrinth, FTB의 일부 모드팩에서 moru.gg의 번역을 찾지 못하는 문제

## [2.2.0] — 2026-12-26

### 추가
- 이미지 속 글자 번역, 이미지를 읽을 모델 선택
- 이전에 번역한 줄을 다른 모드팩에서도 무료로 재사용
- 맵을 리소스팩만으로 번역
- 검수 화면에서 표지판, 책, 채팅, 아이템 설명 등의 게임 내 모습 표시
- 맵의 툴팁, 대화 상자, 전리품 표, 주민 거래, 26.x 데이터팩 번역
- 값의 순서가 바뀐 번역 지원 (`%s of %s`)

### 수정
- 모드팩 폴더와 이름이 같은 모드(KubeJS, FTB Quests 등)의 텍스트 누락
- 맵의 구버전 언어 파일로 인해 마인크래프트의 텍스트까지 번역되는 문제
- 형식이 잘못된 데이터팩 파일을 읽지 못하는 문제
- 색이 지정된 텍스트(Accessories, owo-lib 등)의 번역 오류
- 창이 좁을 때 업데이트 버튼이 잘리는 문제

## [2.1.1] — 2026-12-26

### 수정
- Windows에서 맵 번역을 ZIP으로 저장할 수 없는 문제
- Wine에서 폴더로 된 맵의 번역을 저장할 수 없는 문제

## [2.1.0] — 2026-12-25

### 추가
- 맵 번역
- ChatGPT 로그인
- moru.gg에 등록된 번역 적용
- 폴더, 모드팩 ZIP, 맵 끌어다 놓기
- 번역에서 제외할 모드와 텍스트 종류 선택

### 변경
- 새 번역 엔진: 모드팩의 세계관과 말투 확인, 이름 통일, 전체 검수
- 모드팩 선택부터 적용까지 한 화면씩 진행

### 수정
- 검수에 실패한 줄이 없어도 적용과 등록이 차단되는 문제
- `%p`가 있는 줄의 검사 오류, 리소스팩 파일 이름이 잘리는 문제

## [2.0.1] — 2026-12-01

### 추가
- GuideME (AE2), Oracle Index (Oritech) 안내서 번역
- OpenAI 호환 서버 연결

## [2.0.0] — 2026-12-01

Rust로 새로 작성한 버전입니다. 1.x와 별도로 설치됩니다.

### 추가
- 모든 언어 간 번역
- 대화로 번역 실행
- 모드팩 업데이트 시 추가, 변경된 줄만 번역
- 최대 비용 설정, 배치 API, 대체 모델
- 번역을 게임에 적용, 되돌리기
- 하드코딩된 텍스트가 있는 모드 표시, 모드별 리소스팩 공유

### 변경
- jar를 압축 해제하지 않고 메모리에서 검색. 모드팩 폴더에 파일을 쓰지 않음

1.x의 변경 사항은 [Releases](https://github.com/moru-gg/moru-app/releases)에 있습니다.

[3.0.0-beta.1]: https://github.com/moru-gg/moru-app/releases/tag/v3.0.0-beta.1
[2.2.0]: https://github.com/moru-gg/moru-app/releases/tag/v2.2.0
[2.1.1]: https://github.com/moru-gg/moru-app/releases/tag/v2.1.1
[2.1.0]: https://github.com/moru-gg/moru-app/releases/tag/v2.1.0
[2.0.1]: https://github.com/moru-gg/moru-app/releases/tag/v2.0.1
[2.0.0]: https://github.com/moru-gg/moru-app/releases/tag/v2.0.0
