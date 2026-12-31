#!/usr/bin/env python3
"""private.py <모루 폴더> <결과 파일…>: 사람에게 받을 결과 파일에 모드팩 이름, id, 경로, 사용자와 컴퓨터 이름이 없는지 확인"""
import json, os, pathlib, re, sys

packs = pathlib.Path(sys.argv[1]) / "i"
words = [json.loads((pack / "instance.json").read_text(encoding="utf-8"))["name"] for pack in packs.iterdir()]
words += [pack.name for pack in packs.iterdir()]
words += [name for name in map(os.environ.get, ["USERNAME", "COMPUTERNAME", "USER"]) if name]
# 드라이브나 홈 폴더로 시작하는 경로, 사이트 주소
paths = re.compile(r"\b[A-Za-z]:[\\/]|AppData|Users|/home/|/tmp/|/var/|https?://")
for file in sys.argv[2:]:
    text = pathlib.Path(file).read_text(encoding="utf-8")
    found = [word for word in words if word in text] + paths.findall(text)
    print(file, len(text) >> 10, "KB,", found or "이름과 경로 없음")
    if found:
        sys.exit(1)
