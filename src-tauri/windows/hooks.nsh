; 0.9.9 (src/helper.rs, README 9): удаление лаунчера забирает и разрешение Windows: помощника в Program Files и задание
; планировщика. Это делает сам лаунчер с ключом --coldz-helper-remove: окно Windows только если разрешение было выдано;
; «Нет» в нём удалению не мешает (код всегда 0). При обновлении (/UPDATE) разрешение остаётся.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --coldz-helper-remove'
  ${EndIf}
!macroend
