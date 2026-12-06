# python-core

Tarkov 가격 오버레이의 HTTP 사이드카 (Rust 화면 캡처·OCR + tarkov.dev API).

## 설치

```bash
powershell -ExecutionPolicy Bypass -File scripts\prepare-native.ps1
cd python-core
py -3.11 -m venv .venv
.venv\Scripts\activate
pip install -r requirements.txt
```

테스트에서 비교용 NumPy/OpenCV가 필요한 경우 `pip install -r requirements-dev.txt`.

## 실행

```bash
python main.py
```

서버: `http://127.0.0.1:8765`

## 엔드포인트

- `GET /health` - 상태 확인
- `POST /lookup` - 영역 캡처 → OCR → 가격 조회
  ```json
  { "x": 100, "y": 100, "width": 300, "height": 50 }
  ```
