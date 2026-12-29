---
status: done
branch: panel-closes
started: 2026-12-29
---
# panel-closes - the Start panel never stays stuck on the screen

**Asked for:** "theres a bug. Im stuck here it wont be gone", with a picture of the open Start panel, after "i just search
something then open file explorer" (2026-12-29).

**Cause:** while Windows opens something for the dock, it can let other messages in. The dock is busy then and dropped them. If
that was the message for the next picture, nothing in the dock moved any more, so the panel never slid away.

**Done when:** messages that come while the dock is busy are handled afterwards, and the panel closes on Esc, on a click outside
and when another window comes to the front, even if Windows never gave it the keyboard.

**Now:** in the installed dock since 2026-12-29, tested out of sight. The owner has not tried it yet.
