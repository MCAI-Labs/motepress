"""Build three private-data-free desktop fixtures in a fresh directory."""
from pathlib import Path
import shutil
import sys

root = Path(sys.argv[1])
root.mkdir()
shutil.copyfile("examples/diamond.png", root / "diamond.png")
base = Path("examples/paper-letter.md").read_text(encoding="utf-8")
for n in range(1, 4):
    article = base.replace("WX-001", f"WX-{n:03}").replace("一封写给周末的实验记录", f"实验记录 {n}")
    long_body = ""
    for i in range(10):
        long_body += f"## 观察 {i}\n\n中文、Rust 与跨行文本 " + "测量记录 " * 12 + "\n\n"
        if n == 1:
            long_body += f"![中文图示 {i}](diamond.png)\n\n"
        if n == 2:
            long_body += "| 编号 | 读数 | 说明 |\n| --- | --- | --- |\n| 甲 | 42 | " + "很长的字段" * 8 + " |\n\n"
        if n == 3:
            long_body += "```rust\n" + "let measurement = read_sensor();\n" * 12 + "```\n\n"
    (root / f"{n}.md").write_text(article.replace("[[signature]]", long_body + "[[signature]]"), encoding="utf-8")
