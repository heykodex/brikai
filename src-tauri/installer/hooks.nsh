; Extra steps for the Windows setup wizard. Tauri runs these macros at fixed points in the installer.

!macro NSIS_HOOK_POSTINSTALL
  ; Offer to put the Brik Connector plugin where Roblox Studio looks for plugins.
  ; Only if Roblox has been run on this account, and never in a silent install (/S), which should not touch other apps.
  IfFileExists "$LOCALAPPDATA\Roblox\*.*" 0 brik_skip_plugin
  IfFileExists "$INSTDIR\plugin\BrikConnector.plugin.lua" 0 brik_skip_plugin
    MessageBox MB_YESNO|MB_ICONQUESTION "Install the Brik Connector plugin for Roblox Studio?$\r$\n$\r$\nIt lets Brik Studio read and edit your scripts, and it asks you before every change.$\r$\n$\r$\nIt will be copied to:$\r$\n$LOCALAPPDATA\Roblox\Plugins" /SD IDNO IDNO brik_skip_plugin
    CreateDirectory "$LOCALAPPDATA\Roblox\Plugins"
    CopyFiles /SILENT "$INSTDIR\plugin\BrikConnector.plugin.lua" "$LOCALAPPDATA\Roblox\Plugins\BrikConnector.plugin.lua"
  brik_skip_plugin:
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Take the plugin back out if the installer put it there.
  Delete "$LOCALAPPDATA\Roblox\Plugins\BrikConnector.plugin.lua"
!macroend
