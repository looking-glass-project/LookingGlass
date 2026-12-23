# Mac known issues

Problems specific to the Mac build. The [general limitations](KNOWN_ISSUES.md) apply as well. See [Build and play on macOS](INSTALL-macOS.md) for setup.

| Issue | Workaround |
| --- | --- |
| Co-op between a Mac and a Windows or Linux computer does not connect: the game only pairs matching builds for the same platform. | Play with another Mac built from the same source |
| Co-op between two separate Macs has not been tested. Two windows on one Mac connected over the internet and played in an earlier version. | |
| If the game is force-quit or crashes while hosting co-op, the tunnel helper (`cloudflared`) keeps running. The Windows build does the same. | Quit it in Activity Monitor |
| Holding **Option** to open Setup, then choosing **Quit** in Setup, still starts the game when game files are already set up. | Quit the game afterwards |
| If the game cannot start, for example because a game file is damaged, its icon bounces and it closes without a message. | Hold Option while opening it to run Setup, or run `"/Applications/Looking Glass.app/Contents/MacOS/looking-glass"` in Terminal to see the error |
| Switching from full screen to a window in the game's settings may not apply the chosen window size. | Pick the size again, or use Command+Return |
| Laptop function keys control brightness and volume. | Hold **Fn** for F5, F9 and others, or rebind them |
| Tested with an Xbox controller only. | |
| Not yet tested: 120 Hz displays, external displays, sleep and wake, unplugging a controller mid-game. | |
