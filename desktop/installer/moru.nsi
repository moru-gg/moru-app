; What people download, and what moru 2 and later start when they have got a new version by themselves:
;
;   moru_3.0.0_x64-setup.exe /P /R /UPDATE /ARGS <what the program was started with>
;
; /P asks nothing and shows how far it is, /S shows nothing at all, /R starts the program afterwards.
;
; The version that is there isn't touched before the new one has drawn a window on this computer. Then it is replaced in
; one step: whenever this is cut short, one of the two starts. The old one stays in `before` until the new one has shown
; its window (app/src/arrival.rs).
;
; The folder, the program and what Windows lists have been called `moru 2` since that version. They stay so: shortcuts,
; pinned ones too, lead to the same place. People only see `moru`.

Unicode true
ManifestDPIAware true
RequestExecutionLevel user
SetCompressor /SOLID lzma
SetCompressorDictSize 64

!include LogicLib.nsh
!include FileFunc.nsh
!include Win\COM.nsh
!include Win\Propkey.nsh

; With PREVIEW it goes beside another moru instead of into its place, under names of its own, and leaves that one alone.
!ifdef PREVIEW
  !define SHOWN "moru 3 preview"
  !define KEPT "moru 3 preview"
  !define FILE "moru3-preview"
  !define APP "gg.moru.preview"
  !define SCHEME "moru-preview"
!else
  !define SHOWN "moru"
  !define KEPT "moru 2"
  !define FILE "moru2"
  !define APP "gg.moru.workbench"
  !define SCHEME "moru"
!endif
!define EXE "${FILE}.exe"
!define PLACE "Software\moru\${KEPT}"
!define LISTED "Software\Microsoft\Windows\CurrentVersion\Uninstall\${KEPT}"
; Who opens `moru://…`. Windows puts the address in as it is, with any quotes in it, so the program takes nothing after
; `--open` for an argument of its own.
!define LINKS "Software\Classes\${SCHEME}"
!define OPENS '"$INSTDIR\${EXE}" --open "%1"'

Name "${SHOWN}"
OutFile "${OUT}"
BrandingText "${SHOWN} ${VERSION}"
InstallDir "$LOCALAPPDATA\${KEPT}"
InstallDirRegKey HKCU "${PLACE}" ""

VIProductVersion "${NUMBERS}"
VIFileVersion "${NUMBERS}"
VIAddVersionKey "ProductName" "${SHOWN}"
VIAddVersionKey "FileDescription" "${SHOWN}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "moru"

Var IsPassive
Var IsUpdate
Var Starts
Var Arguments
Var WasHere

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!include MUI2.nsh

; NSIS has a sentence for everything, and in Korean each has both particles after the name.
!macro PLAIN
  !define MUI_PAGE_HEADER_TEXT "${SHOWN} ${VERSION}"
  !define MUI_PAGE_HEADER_SUBTEXT " "
!macroend

!insertmacro PLAIN
!define MUI_DIRECTORYPAGE_TEXT_TOP " "
!define MUI_PAGE_CUSTOMFUNCTION_PRE OnlyTheFirstTime
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro PLAIN
!insertmacro MUI_PAGE_INSTFILES

!insertmacro PLAIN
!ifdef PREVIEW
  !define MUI_UNCONFIRMPAGE_TEXT_TOP " "
  !insertmacro MUI_UNPAGE_CONFIRM
!else
  !define MUI_COMPONENTSPAGE_NODESC
  !define MUI_COMPONENTSPAGE_TEXT_TOP " "
  !insertmacro MUI_UNPAGE_COMPONENTS
!endif
!insertmacro PLAIN
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Japanese"
!insertmacro MUI_LANGUAGE "SimpChinese"

!macro SAY NAME KOREAN ENGLISH JAPANESE CHINESE
  LangString ${NAME} ${LANG_KOREAN} "${KOREAN}"
  LangString ${NAME} ${LANG_ENGLISH} "${ENGLISH}"
  LangString ${NAME} ${LANG_JAPANESE} "${JAPANESE}"
  LangString ${NAME} ${LANG_SIMPCHINESE} "${CHINESE}"
!macroend
!insertmacro SAY Trying "이 컴퓨터에서 켜지는지 확인하는 중" "Checking that it runs on this computer" "このパソコンで動くか確認しています" "正在确认能否在此电脑上运行"
!insertmacro SAY Closing "켜져 있는 ${SHOWN}가 닫히기를 기다리는 중" "Waiting for ${SHOWN} to close" "${SHOWN} が終了するのを待っています" "正在等待 ${SHOWN} 关闭"
!insertmacro SAY Held "다른 프로그램이 파일을 다 볼 때까지 기다리는 중" "Waiting for another program to finish with the file" "ほかのプログラムがファイルを使い終わるのを待っています" "正在等待其他程序用完文件"
!insertmacro SAY IsOpen "${SHOWN}가 켜져 있어요. 닫고 계속할까요?" "${SHOWN} is open. Close it and go on?" "${SHOWN} が起動しています。終了して続けますか？" "${SHOWN} 正在运行。要关闭并继续吗？"
!insertmacro SAY DoesNotRun "이 컴퓨터에서는 moru ${VERSION}이 켜지지 않아요. 지금 있는 것은 그대로예요." "moru ${VERSION} doesn't run on this computer. What was here is as it was." "このパソコンでは moru ${VERSION} が動きません。今のものはそのままです。" "moru ${VERSION} 无法在此电脑上运行。原有版本未作改动。"
!insertmacro SAY StaysOpen "${SHOWN}가 닫히지 않아 설치하지 못했어요. 지금 있는 것은 그대로예요." "${SHOWN} didn't close, so nothing was installed. What was here is as it was." "${SHOWN} が終了しないためインストールできませんでした。今のものはそのままです。" "${SHOWN} 未能关闭，因此没有安装。原有版本未作改动。"
!insertmacro SAY NoRoom "디스크에 ${MEGABYTES} MB가 더 필요해요. 지금 있는 것은 그대로예요." "The disk needs ${MEGABYTES} MB more. What was here is as it was." "ディスクにあと ${MEGABYTES} MB 必要です。今のものはそのままです。" "磁盘还需要 ${MEGABYTES} MB 空间。原有版本未作改动。"
!insertmacro SAY CannotReplace "파일을 바꿀 수 없어 설치하지 못했어요. 지금 있는 것은 그대로예요." "The program couldn't be replaced. What was here is as it was." "ファイルを置き換えられませんでした。今のものはそのままです。" "无法替换文件，因此没有安装。原有版本未作改动。"
!insertmacro SAY Data "번역 작업과 설정도 지우기" "Delete translations and settings too" "翻訳と設定も削除する" "同时删除翻译和设置"

!macro HAS OPTION INTO
  ClearErrors
  ${GetOptions} $R0 "${OPTION}" $R1
  ${IfNot} ${Errors}
    StrCpy ${INTO} 1
  ${EndIf}
!macroend

Function .onInit
  ${GetParameters} $R0
  !insertmacro HAS "/P" $IsPassive
  !insertmacro HAS "/UPDATE" $IsUpdate
  !insertmacro HAS "/R" $Starts
  ClearErrors
  ${GetOptions} $R0 "/ARGS" $Arguments
  ${If} ${Silent}
    StrCpy $IsPassive 1
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${EXE}"
    StrCpy $WasHere 1
  ${EndIf}
FunctionEnd

Function OnlyTheFirstTime
  ${If} $IsPassive = 1
  ${OrIf} $WasHere = 1
    Abort
  ${EndIf}
FunctionEnd

; What helps to find a cause later ($R8) goes into the log of the version that is there: moru 3 has it beside the program,
; moru 2 beside its settings.
Function Note
  StrCpy $R3 "$INSTDIR\${FILE}.log"
  ${IfNot} ${FileExists} "$R3"
    StrCpy $R3 "$LOCALAPPDATA\${APP}\logs\moru.log"
  ${EndIf}
  ${If} ${FileExists} "$R3"
    FileOpen $R2 "$R3" a
    FileSeek $R2 0 END
    FileWrite $R2 "installer of moru ${VERSION}: $R8$\r$\n"
    FileClose $R2
  ${EndIf}
FunctionEnd

; Leaves everything as it was, and says why: $R9 to people, $R8 to the log.
Function Stay
  SetOutPath "$TEMP"
  RMDir /r "$INSTDIR\next"
  RMDir "$INSTDIR"
  StrCpy $R8 "it stays away, $R8"
  Call Note
  ${If} $WasHere = 1
  ${AndIf} $Starts = 1
    Exec '"$INSTDIR\${EXE}" $Arguments'
  ${EndIf}
  ; The version that was here has just been started, and its window would come over this one.
  MessageBox MB_OK|MB_ICONINFORMATION|MB_TOPMOST "$R9" /SD IDOK
  SetErrorLevel 2
  Quit
FunctionEnd

; Waits until nobody has the program open, and ends it when that takes too long. $R0 is 1 when it is closed.
!macro CLOSE UN
Function ${UN}Close
  StrCpy $R0 0
  StrCpy $R1 0
  ${Do}
    ${IfNot} ${FileExists} "$INSTDIR\${EXE}"
      StrCpy $R0 1
      Return
    ${EndIf}
    ClearErrors
    FileOpen $R2 "$INSTDIR\${EXE}" a
    ${IfNot} ${Errors}
      FileClose $R2
      StrCpy $R0 1
      Return
    ${EndIf}
    ${If} $R1 = 0
    ${AndIf} $IsPassive != 1
      MessageBox MB_OKCANCEL|MB_ICONQUESTION "$(IsOpen)" /SD IDOK IDOK +2
      Return
      StrCpy $R1 60
    ${EndIf}
    ${If} $R1 = 60
      nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM ${EXE}'
      Pop $R2
    ${EndIf}
    ${If} $R1 > 100
      Return
    ${EndIf}
    IntOp $R1 $R1 + 1
    Sleep 250
  ${Loop}
FunctionEnd
!macroend
!insertmacro CLOSE ""
!insertmacro CLOSE "un."

; The next two are after `utils.nsh` of tauri-bundler, which made the installer of moru 2.

; Has windows of the program belong to a shortcut's icon.
!macro BELONGS LINK
  !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
  ${If} $0 P<> 0
    ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
    ${If} $1 P<> 0
      ${IPersistFile::Load} $1 '("${LINK}", ${STGM_READWRITE})'
      ${IUnknown::QueryInterface} $0 '("${IID_IPropertyStore}",.r2)'
      ${If} $2 P<> 0
        System::Call 'Oleaut32::SysAllocString(w "${APP}") i.r3'
        System::Call '*${SYSSTRUCT_PROPERTYKEY}(${PKEY_AppUserModel_ID})p.r4'
        System::Call '*${SYSSTRUCT_PROPVARIANT}(${VT_BSTR},,&i4 $3)p.r5'
        ${IPropertyStore::SetValue} $2 '($4,$5)'
        System::Call 'Oleaut32::SysFreeString($3)'
        System::Free $4
        System::Free $5
        ${IPropertyStore::Commit} $2 ""
        ${IUnknown::Release} $2 ""
        ${IPersistFile::Save} $1 '("${LINK}",1)'
      ${EndIf}
      ${IUnknown::Release} $1 ""
    ${EndIf}
    ${IUnknown::Release} $0 ""
  ${EndIf}
!macroend

; Deletes a shortcut if it leads here: moru 1 has one of the same name.
!macro UNLINK LINK
  StrCpy $3 0
  ${If} ${FileExists} "${LINK}"
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
    ${If} $0 P<> 0
      ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}", .r1)'
      ${If} $1 P<> 0
        ${IPersistFile::Load} $1 '("${LINK}", ${STGM_READ})'
        ${IShellLink::GetPath} $0 '(.r2, 260, 0, 4)'
        ${If} $2 == "$INSTDIR\${EXE}"
          StrCpy $3 1
        ${EndIf}
        ${IUnknown::Release} $1 ""
      ${EndIf}
      ${IUnknown::Release} $0 ""
    ${EndIf}
  ${EndIf}
  ${If} $3 = 1
    Delete "${LINK}"
  ${EndIf}
!macroend

; For somebody who has none yet.
!macro LINK FOLDER
  StrCpy $R1 "${FOLDER}\${SHOWN}.lnk"
  !ifndef PREVIEW
    ${If} ${FileExists} "$R1"
      StrCpy $R1 "${FOLDER}\moru 3.lnk"
    ${EndIf}
  !endif
  CreateShortcut "$R1" "$INSTDIR\${EXE}"
  !insertmacro BELONGS "$R1"
!macroend

; For the line over the bar. NSIS writes there what it does with each file.
!macro TELL TEXT
  SetDetailsPrint both
  DetailPrint "${TEXT}"
  SetDetailsPrint listonly
!macroend

; Puts a file that lies in `next` in the place of the one that is there. A virus scanner that looks into one of them is waited
; for, half a minute at most. $R0 is 0 when it can't be done. $R2 says how often it failed, and $R5 is Windows' number for why.
!macro PUT FILE
  StrCpy $R2 0
  ${Do}
    System::Call 'kernel32::MoveFileExW(w "$INSTDIR\next\${FILE}", w "$INSTDIR\${FILE}", i 9) i .R0 ?e'
    Pop $R1
    ${If} $R0 != 0
    ${OrIf} $R2 = 120
      ${ExitDo}
    ${EndIf}
    StrCpy $R5 $R1
    ${If} $R2 = 8
      !insertmacro TELL "$(Held)"
    ${EndIf}
    IntOp $R2 $R2 + 1
    Sleep 250
  ${Loop}
!macroend

Section
  ; moru opens when it is done.
  SetAutoClose true
  SetDetailsPrint listonly

  ; What an installer that was cut short has left is in the way.
  RMDir /r "$INSTDIR\next"
  ${GetRoot} "$INSTDIR" $R1
  ${DriveSpace} "$R1\" "/D=F /S=M" $R2
  ${If} $R2 < ${MEGABYTES}
    StrCpy $R8 "$R1 has only $R2 MB"
    StrCpy $R9 "$(NoRoom)"
    Call Stay
  ${EndIf}
  SetOutPath "$INSTDIR\next"
  SetDetailsPrint both
  File "/oname=${EXE}" "${PROGRAM}"
  SetDetailsPrint listonly
  WriteUninstaller "$INSTDIR\next\uninstall.exe"

  ; It gives up by itself when it takes too long. What it lacks here isn't told in a window of Windows' own, which would
  ; wait for somebody. nsExec starts programs hidden, and in a hidden window nothing is ever drawn.
  !insertmacro TELL "$(Trying)"
  System::Call 'kernel32::SetErrorMode(i 0x8003) i .R1'
  ; A virus scanner may hold the first start of a program it has never seen, so there is a second try. Not after 4, when no
  ; window came in all the time there is (app/src/arrival.rs).
  StrCpy $R4 0
  ${Do}
    ClearErrors
    ExecWait '"$INSTDIR\next\${EXE}" --check' $R0
    ${If} ${Errors}
      StrCpy $R0 1
    ${EndIf}
    ${If} $R0 = 0
    ${OrIf} $R0 = 4
    ${OrIf} $R4 != 0
      ${ExitDo}
    ${EndIf}
    StrCpy $R4 $R0
    Sleep 2000
  ${Loop}
  System::Call 'kernel32::SetErrorMode(i R1)'
  ${If} $R0 != 0
    StrCpy $R8 "its trial ended with $R0"
    ${If} $R4 != 0
      StrCpy $R8 "$R8, the first one with $R4"
    ${EndIf}
    StrCpy $R9 "$(DoesNotRun)"
    Call Stay
  ${ElseIf} $R4 != 0
    StrCpy $R8 "its first trial ended with $R4, the second one went well"
    Call Note
  ${EndIf}

  !insertmacro TELL "$(Closing)"
  Call Close
  ${If} $R0 = 0
    StrCpy $R8 "${EXE} stays open"
    StrCpy $R9 "$(StaysOpen)"
    Call Stay
  ${EndIf}

  ; Whoever only tries it goes back by removing it.
  !ifndef PREVIEW
    ${If} $WasHere = 1
      RMDir /r "$INSTDIR\before"
      CreateDirectory "$INSTDIR\before"
      System::Call 'kernel32::CreateHardLinkW(w "$INSTDIR\before\${EXE}", w "$INSTDIR\${EXE}", p 0) i .R0'
      ${If} $R0 = 0
        CopyFiles /SILENT "$INSTDIR\${EXE}" "$INSTDIR\before\${EXE}"
      ${EndIf}
    ${EndIf}
  !endif
  !insertmacro PUT "${EXE}"
  ${If} $R0 = 0
    RMDir /r "$INSTDIR\before"
    StrCpy $R8 "${EXE} can't be replaced, error $R5"
    StrCpy $R9 "$(CannotReplace)"
    Call Stay
  ${ElseIf} $R2 != 0
    StrCpy $R8 "${EXE} was replaced after $R2 times in vain, error $R5"
    Call Note
  ${EndIf}
  !insertmacro PUT "uninstall.exe"
  SetOutPath "$INSTDIR"
  RMDir /r "$INSTDIR\next"

  WriteRegStr HKCU "${PLACE}" "" "$INSTDIR"
  WriteRegStr HKCU "${LISTED}" "DisplayName" "${SHOWN}"
  WriteRegStr HKCU "${LISTED}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${LISTED}" "DisplayIcon" '"$INSTDIR\${EXE}"'
  WriteRegStr HKCU "${LISTED}" "Publisher" "moru"
  WriteRegStr HKCU "${LISTED}" "URLInfoAbout" "https://moru.gg"
  WriteRegStr HKCU "${LISTED}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${LISTED}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${LISTED}" "MainBinaryName" "${EXE}"
  WriteRegDWORD HKCU "${LISTED}" "NoModify" 1
  WriteRegDWORD HKCU "${LISTED}" "NoRepair" 1
  WriteRegDWORD HKCU "${LISTED}" "EstimatedSize" ${KILOBYTES}

  WriteRegStr HKCU "${LINKS}" "" "URL:${SHOWN}"
  WriteRegStr HKCU "${LINKS}" "URL Protocol" ""
  WriteRegStr HKCU "${LINKS}\DefaultIcon" "" '"$INSTDIR\${EXE}",0'
  WriteRegStr HKCU "${LINKS}\shell\open\command" "" '${OPENS}'

  ${If} $WasHere != 1
  ${AndIf} $IsUpdate != 1
    !insertmacro LINK "$SMPROGRAMS"
    !insertmacro LINK "$DESKTOP"
  ${EndIf}
SectionEnd

Function .onInstSuccess
  ; Whoever has clicked it wants to see moru.
  ${If} $IsPassive != 1
  ${OrIf} $Starts = 1
    Exec '"$INSTDIR\${EXE}" $Arguments'
  ${EndIf}
FunctionEnd

; A file couldn't be written, or somebody closed the window.
Function .onInstFailed
  SetOutPath "$TEMP"
  RMDir /r "$INSTDIR\next"
FunctionEnd

Function un.onInit
  ${GetParameters} $R0
  !insertmacro HAS "/P" $IsPassive
  ${If} ${Silent}
    StrCpy $IsPassive 1
  ${EndIf}
FunctionEnd

; Takes away what leads here from a folder: packs have shortcuts as well, by their own names.
!macro UNLINK_ALL FOLDER
  FindFirst $R5 $R6 "${FOLDER}\*.lnk"
  ${DoWhile} $R6 != ""
    !insertmacro UNLINK "${FOLDER}\$R6"
    FindNext $R5 $R6
  ${Loop}
  FindClose $R5
!macroend

Section "un.${SHOWN}"
  SectionIn RO
  Call un.Close
  ${If} $R0 = 0
    Abort "$(StaysOpen)"
  ${EndIf}
  ; Nobody stays signed in to Microsoft here. A moru 2 that has come back doesn't know what is meant and opens, so it is ended
  ; after five seconds.
  nsExec::Exec /TIMEOUT=5000 '"$INSTDIR\${EXE}" --sign-out'
  Pop $R2
  Call un.Close
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\${FILE}.fell.exe"
  Delete "$INSTDIR\${FILE}.log"
  RMDir /r "$INSTDIR\next"
  RMDir /r "$INSTDIR\before"
  RMDir /r "$INSTDIR\golden"
  RMDir /r "$INSTDIR\tutorial"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  !insertmacro UNLINK_ALL "$SMPROGRAMS"
  !insertmacro UNLINK_ALL "$DESKTOP"
  DeleteRegKey HKCU "${LISTED}"
  ; Unless another program has them by now.
  ReadRegStr $R0 HKCU "${LINKS}\shell\open\command" ""
  ${If} $R0 == '${OPENS}'
    DeleteRegKey HKCU "${LINKS}"
  ${EndIf}
  !ifdef PREVIEW
    DeleteRegKey HKCU "${PLACE}"
    DeleteRegKey /ifempty HKCU "Software\moru"
  !endif
SectionEnd

; Packs and worlds aren't in there, and stay.
!ifndef PREVIEW
  Section /o "un.$(Data)"
    DeleteRegKey HKCU "${PLACE}"
    DeleteRegKey /ifempty HKCU "Software\moru"
    RMDir /r "$LOCALAPPDATA\${APP}"
    RMDir /r "$APPDATA\${APP}"
  SectionEnd
!endif
