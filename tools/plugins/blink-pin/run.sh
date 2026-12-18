python3 - {{pin}} {{times}} <<'PY'
import sys, time
from gpiozero import LED
pin, times = int(sys.argv[1]), int(sys.argv[2])
led = LED(pin)
for i in range(times):
    led.on(); time.sleep(0.3); led.off(); time.sleep(0.3)
print(f"GPIO{pin}: blinked {times} times")
PY
