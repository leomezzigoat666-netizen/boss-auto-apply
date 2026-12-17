"""一条命令启动本地工作站：python run.py（实际用 py run.py）。

绑定固定 127.0.0.1:8765，禁止公网监听；启动后可选打开浏览器。
"""
import sys
import threading
import webbrowser

from server.config import HOST, PORT, VERSION


def main():
    try:
        import uvicorn
    except ImportError:
        print("缺少依赖，请先执行：py -m pip install -r requirements.txt")
        sys.exit(1)

    def _open():
        webbrowser.open("http://%s:%d/" % (HOST, PORT))

    if "--no-browser" not in sys.argv:
        threading.Timer(1.5, _open).start()

    print("boss-workstation %s -> http://%s:%d/ (docs: /docs)" % (VERSION, HOST, PORT))
    uvicorn.run("server.main:app", host=HOST, port=PORT, log_level="info")


if __name__ == "__main__":
    main()
