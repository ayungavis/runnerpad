Output .github/demo.gif

Set Shell bash
Set FontSize 20
Set Width 1160
Set Height 620
Set Padding 24
Set Theme "Catppuccin Mocha"
Set TypingSpeed 60ms
Set Framerate 20
Set WaitTimeout 120s

Hide
Type "export RUNNERPAD_HOME=$HOME/.cache/runnerpad-demo/home PATH=$HOME/.cache/runnerpad-demo/bin:$PATH"
Enter
Type "mkdir -p ~/.cache/runnerpad-demo/bin && printf '#!/bin/sh\necho demo-mac\n' > ~/.cache/runnerpad-demo/bin/scutil"
Enter
Type "chmod +x ~/.cache/runnerpad-demo/bin/scutil && cd ~/.cache/runnerpad-demo/code && clear"
Enter
Wait+Screen /^>\s*$/
Show

Sleep 500ms
Type "cd my-app"
Enter
Sleep 500ms
Type "runnerpad up"
Sleep 400ms
Enter
Wait+Screen /Setting up/
Sleep 1s
Hide
Wait+Screen /Authentication/
Show
Wait+Screen /Waiting for GitHub/
Sleep 1s
Hide
Wait+Screen /Online\. In/
Show
Sleep 4s
Type "runnerpad doctor"
Sleep 400ms
Enter
Wait+Screen /my-app is online/
Sleep 4s
