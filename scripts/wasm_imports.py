import sys

b = open(sys.argv[1], "rb").read()


def leb(i):
    r = s = 0
    while True:
        x = b[i]
        i += 1
        r |= (x & 0x7F) << s
        s += 7
        if x < 0x80:
            return r, i


i, count = 8, 0
while i < len(b):
    sid = b[i]
    n, i = leb(i + 1)
    if sid == 2:
        count, _ = leb(i)
        break
    i += n
print("imports:", count)
sys.exit(1 if count else 0)
