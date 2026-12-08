# OSSM — Open Source Secret Manager

프로젝트 안의 비밀값(주민번호, API 키 등)을 `[[MASKED-UUID]]` 토큰으로 한 번에 치환하고,
언제든 되돌리고 다시 적용할 수 있는 Rust CLI입니다. 매핑은 프로젝트 **밖**에 저장됩니다.

```
C:\secrets\react-hello-project\secrets.ossm
"921212-1234567"	[[MASKED-5d1149c5-c5b7-4d91-b293-7a7b6d36ad87]]
```

## 설치 (Windows)

```powershell
irm https://github.com/opensource-secret-manager/ossm-core/releases/latest/download/install.ps1 | iex
```

또는 [Releases](https://github.com/opensource-secret-manager/ossm-core/releases)에서 `ossm.exe`를 받아 PATH에 두세요.
Rust가 있다면: `cargo install --git https://github.com/opensource-secret-manager/ossm-core`

## 설치 (macOS / Linux)

macOS Apple Silicon·Intel 및 Linux x64 (glibc 2.35+, 예: Ubuntu 22.04 이상)를 지원 대상으로 합니다. `v0.2.0`부터 OS별 릴리스가 생성됩니다.

```sh
curl -fsSL https://github.com/opensource-secret-manager/ossm-core/releases/latest/download/install.sh -o /tmp/ossm-install.sh
sh /tmp/ossm-install.sh
export PATH="$HOME/.local/bin:$PATH"
```

설치 위치는 기본 `~/.local/bin`이며 `OSSM_BIN_DIR`로 변경할 수 있습니다. PATH 설정은 사용하는 셸 설정 파일에도 추가하세요.
두 설치 스크립트는 같은 릴리스의 실행 파일과 SHA256을 비교한 뒤 교체하며, 검증 실패 시 기존 설치를 보존합니다.
특정 버전 설치는 `OSSM_VERSION=v0.2.0` 환경 변수로 지정합니다. Windows에서는 `$env:OSSM_VERSION = 'v0.2.0'`을 사용합니다.

## 사용법

```powershell
cd react-hello-project
ossm init                    # C:\secrets\react-hello-project\secrets.ossm 생성
ossm add "921212-1234567"    # 비밀값 등록 → [[MASKED-UUID]] 자동 생성
ossm mask -f ./              # 비밀값 → 토큰
ossm unmask -f ./            # 토큰 → 비밀값
ossm list                    # 1~2글자는 그대로, 긴 값은 앞 2글자만 표시
ossm mask --dry-run          # 바뀔 파일만 미리 보기
ossm import .env             # .env 값 일괄 등록 (숫자·true/false·6자 미만 값은 건너뜀)
ossm import .env --keys API_KEY,DB_PASS   # 지정한 키만 등록 (--all: 모두)
ossm import .env --dry-run --json         # 키 이름과 추천 여부만 출력 (값은 출력하지 않음)
ossm scan --stdin --json     # 입력 텍스트 속 비밀값·토큰 위치(UTF-16)만 출력 — 편집기 표시용
```

- Windows 저장 위치: 기존과 동일한 현재 드라이브 루트의 `secrets\<폴더명>\secrets.ossm`
- macOS 저장 위치: `~/Library/Application Support/ossm/<폴더명>/secrets.ossm`
- Linux 저장 위치: `${XDG_DATA_HOME:-~/.local/share}/ossm/<폴더명>/secrets.ossm`
- `--project`로 이름을, `OSSM_HOME`으로 저장 루트를 변경합니다. 같은 이름의 프로젝트 폴더는 같은 저장소를 사용하므로 필요하면 `--project`로 구분하세요.
- macOS·Linux에서는 프로젝트 저장 폴더를 `0700`, 비밀값 파일을 `0600` 권한으로 생성합니다.
- 프로그램 연동은 `ossm add --stdin`으로 비밀값을 전달할 수 있습니다. 입력은 공백을 포함해 그대로 사용하며 탭·줄바꿈은 허용하지 않습니다.
- `ossm import`는 `KEY=VALUE`, `export KEY=VALUE`, 작은·큰따옴표 값, `#` 주석을 읽습니다. `PORT=3000` 같은 값을 등록하면 프로젝트의 모든 `3000`이 치환되므로 숫자·불리언·6자 미만 값은 기본으로 건너뜁니다. 출력에는 키 이름만 나오고 값은 나오지 않습니다.
- `ossm scan --stdin --json`은 `{"initialized","count","matches":[{"start","end","kind":"secret"|"token"}]}`를 출력합니다. 저장소가 없으면 `initialized:false`로 성공 종료합니다.
- 편집기 연동은 `ossm mask --stdin` / `ossm unmask --stdin`을 사용합니다. 입력한 텍스트만 변환해 표준출력으로 반환하며 파일은 수정하지 않습니다. 여러 줄 텍스트도 처리합니다.
- 파일 형식: v2 헤더 다음에 `"원래값"<TAB>토큰`, 한 줄에 하나. 값 안의 `"`는 `""`로 저장하고 역슬래시는 그대로 유지합니다. `#`으로 시작하는 값도 큰따옴표 안에 저장됩니다.
- 이전 형식도 읽을 수 있으며, 새 값을 저장할 때 v2 형식으로 변환합니다. 헤더와 큰따옴표 밖의 `#` 주석은 비밀값으로 읽지 않습니다.
- `mask`/`unmask` 대상 경로가 없으면 `WARNING`을 출력하고 파일 처리 없이 성공 종료합니다.

## 동작 방식

- **Aho-Corasick** (ripgrep과 같은 알고리즘): 등록된 비밀값이 몇 개든 파일당 한 번만 읽습니다. 겹치면 가장 긴 값 우선.
- `.gitignore`, `.git`, `node_modules`, `target`, 바이너리 파일은 건너뜁니다.
- 파일은 병렬(rayon)로 처리하며, 같은 폴더의 고유한 임시 파일에 쓴 뒤 원본을 교체합니다. 기존 `.ossm-tmp` 파일을 임시 파일로 덮어쓰지 않습니다.
- `mask`/`unmask`는 여러 번 실행해도 결과가 같습니다.

> ⚠️ `secrets.ossm`은 평문입니다. 비밀값 저장 폴더를 백업하되 Git 저장소에는 넣지 마세요.

## 릴리스

`Cargo.toml`과 `Cargo.lock` 버전을 올리고 커밋한 뒤 동일한 태그를 푸시합니다. 예: `git tag v0.2.0 && git push origin main v0.2.0`.
GitHub Actions가 Windows x64, macOS arm64·x64, Linux x64에서 테스트·빌드합니다. 모두 성공해야 실행 파일, 각 SHA256 및 두 설치 스크립트를 Release에 게시합니다.
태그와 Cargo 버전이 다르면 배포가 실패합니다. 기존 Windows 설치 주소 `ossm.exe`도 유지합니다.

## License

Apache License 2.0. See [LICENSE](LICENSE).
