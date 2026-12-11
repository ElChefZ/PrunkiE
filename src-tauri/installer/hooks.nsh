; PrunkiE: nas páginas de boas-vindas e de conclusão, a logo se forma em caracteres, como na tela inicial do app.
; É texto (Consolas num RichEdit do próprio Windows), não imagem: fica nítido em qualquer escala de tela.
; Os quadros saem de gerar-frames.ps1 (prunkie-frames.txt). Sem plugins de terceiros: só nsDialogs e System.

Var PkRE
Var PkFile
Var PkFmtAmber
Var PkFmtWord
Var PkParaLogo
Var PkParaWord
Var PkCaret
Var PkTicks

!define PK_ROWS 19
!define PK_WORDSTART 855 ; 19 linhas x (44 colunas + 1 quebra)

; Vale para a próxima página inserida pelo instalador: a de boas-vindas.
!define MUI_PAGE_CUSTOMFUNCTION_SHOW PkWelcomeShow
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE PkLeave

!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_PAGE_CUSTOMFUNCTION_SHOW PkFinishShow
  !define MUI_PAGE_CUSTOMFUNCTION_LEAVE PkLeave
!macroend

Function PkWelcomeShow
  Call PkStart
FunctionEnd

Function PkFinishShow
  Call PkStart
FunctionEnd

; Cria a área escura com a logo no lugar da imagem lateral.
Function PkStart
  Push $0
  Push $1
  Push $2
  Push $3
  ; A imagem lateral é o primeiro controle de imagem da página (boas-vindas ou conclusão).
  FindWindow $1 "#32770" "" $HWNDPARENT
  FindWindow $0 "Static" "" $1
  ShowWindow $0 ${SW_HIDE}
  System::Call 'kernel32::LoadLibrary(t "Msftedit.dll")'
  ; WS_CHILD|WS_VISIBLE|ES_MULTILINE|ES_READONLY
  nsDialogs::CreateControl "RICHEDIT50W" 0x50000804 0 0u 0u 109u 193u ""
  Pop $PkRE
  SendMessage $PkRE 0x443 0 0x00100E0D               ; EM_SETBKGNDCOLOR: fundo do app (#0d0e10)
  SendMessage $PkRE 0x43F 1 0                        ; EM_HIDESELECTION

  ; Margem de cima: a logo fica um pouco acima do meio.
  System::Call '*(i,i,i,i)p.r1'
  System::Call 'user32::GetClientRect(p $PkRE, p r1)'
  System::Call '*$1(i,i,i.r2,i.r3)'
  IntOp $3 $3 * 30
  IntOp $3 $3 / 100
  System::Call '*$1(i 0, i r3, i r2, i 10000)'
  SendMessage $PkRE 0xB3 0 $1                        ; EM_SETRECT
  System::Free $1

  ; Letra padrão: Consolas miúda, cinza (#66635d).
  System::Alloc 116
  Pop $1
  System::Call '*$1(i 116, i 0xE0000000, i 0, i 82, i 0, i 0x005D6366)'
  IntOp $2 $1 + 26
  System::Call '*$2(&w32 "Consolas")'
  SendMessage $PkRE 0x444 0 $1                       ; EM_SETCHARFORMAT, SCF_DEFAULT
  System::Free $1

  ; Âmbar (#b17d31) para olhos, antenas e o ruído enquanto forma.
  System::Alloc 116
  Pop $PkFmtAmber
  System::Call '*$PkFmtAmber(i 116, i 0x40000000, i 0, i 0, i 0, i 0x00317DB1)'

  ; Nome "prunkie" maior, em marfim (#e7e3da).
  System::Alloc 116
  Pop $PkFmtWord
  System::Call '*$PkFmtWord(i 116, i 0xE0000000, i 0, i 230, i 0, i 0x00DAE3E7)'
  IntOp $2 $PkFmtWord + 26
  System::Call '*$2(&w32 "Consolas")'

  ; Parágrafo da logo: centralizado, linhas coladas (5,8 px como no app).
  System::Alloc 188
  Pop $PkParaLogo
  System::Call '*$PkParaLogo(i 188, i 0x1C8)'
  IntOp $2 $PkParaLogo + 24
  System::Call '*$2(&i2 3)'
  IntOp $2 $PkParaLogo + 164
  System::Call '*$2(i 87)'
  IntOp $2 $PkParaLogo + 170
  System::Call '*$2(&i1 4)'

  ; Parágrafo do nome: centralizado, espaço acima.
  System::Alloc 188
  Pop $PkParaWord
  System::Call '*$PkParaWord(i 188, i 0x1C8)'
  IntOp $2 $PkParaWord + 24
  System::Call '*$2(&i2 3)'
  IntOp $2 $PkParaWord + 156
  System::Call '*$2(i 260)'

  InitPluginsDir
  File "/oname=$PLUGINSDIR\pk-frames.txt" "${__FILEDIR__}\prunkie-frames.txt"
  FileOpen $PkFile "$PLUGINSDIR\pk-frames.txt" r
  StrCpy $PkCaret -1
  StrCpy $PkTicks 0
  Call PkTick
  ${NSD_CreateTimer} PkTick 80
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

; Um passo da animação: o próximo quadro, ou o cursor piscando depois que a logo se formou.
Function PkTick
  Push $0
  Push $1
  Push $2
  Push $3
  IntCmp $PkCaret -1 frame
  ; Cursor: alterna a cada ~0,5 s.
  IntOp $PkTicks $PkTicks + 1
  IntOp $0 $PkTicks % 6
  IntCmp $0 0 0 done done
  IntOp $0 $PkTicks / 6
  IntOp $0 $0 % 2
  IntOp $1 $PkCaret + 1
  SendMessage $PkRE 0xB1 $PkCaret $1                 ; EM_SETSEL no cursor
  StrCmp $0 0 0 +3
  SendMessage $PkRE 0xC2 0 "STR:█"                   ; EM_REPLACESEL
  Goto +2
  SendMessage $PkRE 0xC2 0 "STR: "
  SendMessage $PkRE 0xB1 $PkCaret $1
  SendMessage $PkRE 0x444 1 $PkFmtAmber
  Goto done

frame:
  StrCpy $0 ""
  StrCpy $2 0
  rows:
    ClearErrors
    FileRead $PkFile $1
    IfErrors last
    StrCpy $1 $1 -2
    StrCpy $0 "$0$1$\r$\n"
    IntOp $2 $2 + 1
    IntCmp $2 ${PK_ROWS} 0 rows
  SendMessage $PkRE 0x0B 0 0                         ; WM_SETREDRAW off
  SendMessage $PkRE 0x0C 0 "STR:$0prunkie "          ; WM_SETTEXT
  SendMessage $PkRE 0xB1 0 ${PK_WORDSTART}
  SendMessage $PkRE 0x447 0 $PkParaLogo              ; EM_SETPARAFORMAT
  FileRead $PkFile $2                                ; quantos trechos em âmbar
  IntOp $2 $2 + 0
  amber:
    IntCmp $2 0 word word
    FileRead $PkFile $1
    IntOp $1 $1 + 0
    FileRead $PkFile $3
    IntOp $3 $3 + $1
    SendMessage $PkRE 0xB1 $1 $3
    SendMessage $PkRE 0x444 1 $PkFmtAmber
    IntOp $2 $2 - 1
    Goto amber
  word:
  SendMessage $PkRE 0xB1 ${PK_WORDSTART} -1
  SendMessage $PkRE 0x447 0 $PkParaWord
  SendMessage $PkRE 0x444 1 $PkFmtWord
  SendMessage $PkRE 0xB1 0 0
  SendMessage $PkRE 0x0B 1 0                         ; WM_SETREDRAW on
  System::Call 'user32::InvalidateRect(p $PkRE, p 0, i 1)'
  Goto done

last:
  ; Acabaram os quadros: a logo fica formada e o cursor começa a piscar.
  FileClose $PkFile
  StrCpy $PkFile ""
  IntOp $PkCaret ${PK_WORDSTART} + 7
  SendMessage $PkRE 0xB1 $PkCaret -1
  SendMessage $PkRE 0x444 1 $PkFmtAmber
  SendMessage $PkRE 0xB1 0 0

done:
  Pop $3
  Pop $2
  Pop $1
  Pop $0
FunctionEnd

Function PkLeave
  ${NSD_KillTimer} PkTick
  StrCmp $PkFile "" +2
  FileClose $PkFile
  StrCpy $PkFile ""
  System::Free $PkFmtAmber
  System::Free $PkFmtWord
  System::Free $PkParaLogo
  System::Free $PkParaWord
FunctionEnd
