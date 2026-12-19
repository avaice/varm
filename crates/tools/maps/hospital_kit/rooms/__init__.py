# 部屋の作り方。このフォルダのモジュールを全部読み込み、@shell.room で登録させる
# 読めないモジュールは飛ばして知らせる（ほかの部屋の作業を止めない）
import importlib
import pkgutil
import sys
import traceback

for _m in sorted(pkgutil.iter_modules(__path__), key=lambda m: m.name):
    try:
        importlib.import_module(f"{__name__}.{_m.name}")
    except Exception:
        print(f"rooms/{_m.name}.py を読めません", file=sys.stderr)
        traceback.print_exc()
