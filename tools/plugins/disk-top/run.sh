p={{path}}; n={{count}}
case "$p" in "~"|"~/"*) p="$HOME${p#\~}";; esac
du -x -k -d 1 "$p" 2>/dev/null | sort -rn | head -n $((n + 1)) | python3 -c '
import json, sys
rows = []
for line in sys.stdin:
    kb, path = line.rstrip("\n").split("\t", 1)
    rows.append({"folder": path, "size_mb": round(int(kb) / 1024, 1)})
print(json.dumps(rows))'
