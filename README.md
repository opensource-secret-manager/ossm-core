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

## 사용법

```powershell
cd react-hello-project
ossm init                    # C:\secrets\react-hello-project\secrets.ossm 생성
ossm add "921212-1234567"    # 비밀값 등록 → [[MASKED-UUID]] 자동 생성
ossm mask -f ./              # 비밀값 → 토큰
ossm unmask -f ./            # 토큰 → 비밀값
ossm list                    # 1~2글자는 그대로, 긴 값은 앞 2글자만 표시
ossm mask --dry-run          # 바뀔 파일만 미리 보기
```

- 저장 위치: 현재 드라이브 루트의 `secrets\<폴더명>\secrets.ossm` (`--project`로 이름 변경, `OSSM_HOME`으로 루트 변경)
- 파일 형식: v2 헤더 다음에 `"원래값"<TAB>토큰`, 한 줄에 하나. 값 안의 `"`는 `""`로 저장하고 역슬래시는 그대로 유지합니다. `#`으로 시작하는 값도 큰따옴표 안에 저장됩니다.
- 이전 형식도 읽을 수 있으며, 새 값을 저장할 때 v2 형식으로 변환합니다. 헤더와 큰따옴표 밖의 `#` 주석은 비밀값으로 읽지 않습니다.
- `mask`/`unmask` 대상 경로가 없으면 `WARNING`을 출력하고 파일 처리 없이 성공 종료합니다.

## 동작 방식

- **Aho-Corasick** (ripgrep과 같은 알고리즘): 등록된 비밀값이 몇 개든 파일당 한 번만 읽습니다. 겹치면 가장 긴 값 우선.
- `.gitignore`, `.git`, `node_modules`, `target`, 바이너리 파일은 건너뜁니다.
- 파일은 병렬(rayon)로 처리하며, 같은 폴더의 고유한 임시 파일에 쓴 뒤 원본을 교체합니다. 기존 `.ossm-tmp` 파일을 임시 파일로 덮어쓰지 않습니다.
- `mask`/`unmask`는 여러 번 실행해도 결과가 같습니다.

> ⚠️ `secrets.ossm`은 평문입니다. 드라이브 루트 `secrets` 폴더를 백업하되 저장소에는 절대 넣지 마세요.

## 릴리스

`git tag v0.1.0 && git push --tags` → GitHub Actions가 `ossm.exe`, `install.ps1`, sha256을 Releases에 올립니다.

## License

Apache License 2.0. See [LICENSE](LICENSE).
