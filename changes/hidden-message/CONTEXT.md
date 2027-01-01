---
status: check
branch: hidden-message
started: 2027-01-01
---
# hidden-message - a message of Windows never lies hidden behind the dock

**Asked for:** "I open the search windows, then I click Roblox. Then it so happens that it pops up that the Roblox shortcut is not
available ... and it's just hidden on the background. So I can't click anything" (2027-01-01).

**Cause:** Windows shows that message before it returns to the program that opens the shortcut. The dock waited for that on its own
thread, so it took no clicks, and the Start panel stayed open above the message until the end.

**Done when:** the Start panel closes before anything opens, the dock goes on meanwhile, and such a message comes to the front.

**Built:** `opening.rs` opens everything on a thread of its own. Messages belong to a window that lies as high as the dock, and get
the keyboard once. The same shortcut clicked again shows its message again instead of a second one.

**Tested with:** `cargo test --test opening -- --ignored`, which shows the real message on the screen for a moment.

**Now:** waiting for the owner to publish 0.1.4.
