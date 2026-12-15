import socket, os, threading, time

p = "/tmp/kryptos-manual-stall.sock"
try:
    os.unlink(p)
except FileNotFoundError:
    pass
s = socket.socket(socket.AF_UNIX)
s.bind(p)
s.listen(4)


def serve():
    while True:
        c, _ = s.accept()
        threading.Thread(target=lambda c=c: time.sleep(30), daemon=True).start()


threading.Thread(target=serve, daemon=True).start()
time.sleep(25)
