; Included by Tauri's NSIS template ahead of its pages (tauri.windows.conf.json > installerHooks).
; Topify needs none of the install hooks; this only moves the header picture to the right of the
; page title, where most installers have it. Modern UI's default is the left.
!define MUI_HEADERIMAGE_RIGHT
