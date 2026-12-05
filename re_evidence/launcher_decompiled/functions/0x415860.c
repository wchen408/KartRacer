// rea decompile_all
// name: FUN_00415860
// address: 0x415860
// body: available
// range: 0x415860-0x4159b6 inclusive
// range: 0x4159c0-0x4160ee inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Ghidra Listing reports a terminal call at 0x416091 to EXTERNAL:0x8 KERNEL32.DLL::ExitProcess (external=true, thunk=false, hasNoReturn=true); fallthrough is excluded by Ghidra's flow model. This records Ghidra's FunctionManager flag, not an independent verification that the callee cannot return.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined4 FUN_00415860(void)

{
  char cVar1;
  DWORD DVar2;
  int iVar3;
  undefined4 uVar4;
  BOOL BVar5;
  size_t sVar6;
  HANDLE hConsoleHandle;
  FILE *pFVar7;
  char *_Dest;
  LPSTR *ppCVar8;
  _PROCESS_INFORMATION *p_Var9;
  char *_Str;
  ushort uVar10;
  LPDWORD lpNumberOfEventsRead;
  DWORD *pDVar11;
  undefined2 uVar12;
  undefined2 in_stack_fffffa50;
  undefined2 uVar13;
  undefined2 in_stack_fffffa52;
  DWORD *lpMultiByteStr;
  undefined2 in_stack_fffffa54;
  _PROCESS_INFORMATION _Stack_594;
  _STARTUPINFOA _Stack_584;
  DWORD aDStack_540 [66];
  char local_438 [252];
  uint uStack_33c;
  undefined1 local_335;
  undefined1 uStack_219;
  short sStack_218;
  short sStack_216;
  int iStack_214;
  _CONSOLE_SCREEN_BUFFER_INFO local_210 [22];
  undefined1 uStack_19;
  
  FUN_00401550();
  DAT_00417348 = GetStdHandle(0xfffffff5);
  SetConsoleTitleA("KartRider Launcher");
  FUN_004114e0();
  DVar2 = GetFileAttributesA("KartRider.exe");
  if ((DVar2 == 0xffffffff) || ((DVar2 & 0x10) != 0)) {
    FUN_004141d0();
    SetConsoleTextAttribute(DAT_00417348,0xc);
    FUN_004053c0((byte *)"%s file not found!\n",
                 (float10)CONCAT28(in_stack_fffffa54,
                                   CONCAT26(in_stack_fffffa52,
                                            CONCAT24(in_stack_fffffa50,"KartRider.exe"))));
    SetConsoleTextAttribute(DAT_00417348,7);
    puts("\nPress any key to continue");
    FUN_00414250();
    uVar4 = 0;
  }
  else {
    GetCurrentDirectoryA(0x104,&DAT_004171e0);
    _Dest = local_438;
    _snprintf(_Dest,0x104,"%s\\Profile\\%s",0x71e0,&DAT_0041803e);
    local_335 = 0;
    _snprintf(&DAT_00417460,0x104,"%s\\launcher.xml",(short)_Dest);
    DAT_00417563 = 0;
    _snprintf((char *)local_210,0x104,"%s\\Profile",0x71e0);
    _Stack_594.hThread = CreateDirectoryA_exref;
    CreateDirectoryA((LPCSTR)local_210,(LPSECURITY_ATTRIBUTES)0x0);
    uVar10 = 0;
    (*_Stack_594.hThread)();
    iVar3 = FUN_00414a80();
    uVar4 = 1;
    if (iVar3 == 0) {
      FUN_00411770();
      lpNumberOfEventsRead = (LPDWORD)(uint)uVar10;
      do {
        BVar5 = GetConsoleScreenBufferInfo(DAT_00417348,local_210);
        if (BVar5 != 0) {
          _Dest = (char *)((int)sStack_218 * (int)sStack_216);
          FillConsoleOutputCharacterW(DAT_00417348,L' ',(DWORD)_Dest,(COORD)0x0,&uStack_33c);
          uVar10 = 0;
          FillConsoleOutputAttribute
                    (DAT_00417348,local_210[0].dwSize.X,(DWORD)_Dest,(COORD)0x0,&uStack_33c);
          SetConsoleCursorPosition(DAT_00417348,(COORD)0x0);
          lpNumberOfEventsRead = (LPDWORD)(uint)uVar10;
        }
        SetConsoleTextAttribute(DAT_00417348,0xb);
        FUN_004053c0((byte *)"KartRider PV:%d (by LAON)\n",
                     (float10)CONCAT28((short)lpNumberOfEventsRead,CONCAT44(_Dest,0x368)));
        SetConsoleTextAttribute(DAT_00417348,7);
        putchar(10);
        SetConsoleTextAttribute(DAT_00417348,0xe);
        sVar6 = wcslen(L"※注意※\n");
        WriteConsoleW(DAT_00417348,&DAT_004180c6,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        SetConsoleTextAttribute(DAT_00417348,0xf);
        sVar6 = wcslen(L"本版在陆服 2009 版本基础上打造。\n");
        WriteConsoleW(DAT_00417348,&DAT_004180d4,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        sVar6 = wcslen(
                      L"无需考驾照，可以直接体验陆服初级~L1 四个经典频道，在 Windows 10、Windows 11 下，相比《童话之谜》、《回望初心》极大减少输入延迟。\n"
                      );
        WriteConsoleW(DAT_00417348,&DAT_00418100,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        sVar6 = wcslen(
                      L"小屋、驾照功能无法使用，不支持更名，如果介意，请更换《童话之谜》版本。\n"
                      );
        WriteConsoleW(DAT_00417348,&DAT_004181a0,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        sVar6 = wcslen(L"免费游戏，严禁盗卖；擦亮眼睛，谨防上当。\n");
        WriteConsoleW(DAT_00417348,&DAT_004181ec,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        sVar6 = wcslen(
                      L"君子爱财，取之有道，如果缺钱，请通过自己的劳动、合法合理项目创业、正规贷款等合法方式筹集资金，别对本游戏打歪主意。\n"
                      );
        WriteConsoleW(DAT_00417348,&DAT_00418218,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        SetConsoleTextAttribute(DAT_00417348,7);
        putchar(10);
        sVar6 = wcslen(
                      L"你可以输入下列括号中的字母来进行相应操作。/Please press a key to continue...\n"
                      );
        WriteConsoleW(DAT_00417348,&DAT_00418290,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        sVar6 = wcslen(L"-[r]: 开始游戏/Run KartRider\n");
        WriteConsoleW(DAT_00417348,&DAT_00418304,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        sVar6 = wcslen(L"-[e]: 退出/Exit\n");
        WriteConsoleW(DAT_00417348,&DAT_00418338,sVar6,(LPDWORD)local_210,(LPVOID)0x0);
        hConsoleHandle = GetStdHandle(0xfffffff6);
        GetConsoleMode(hConsoleHandle,&uStack_33c);
        SetConsoleMode(hConsoleHandle,uStack_33c & 0xfffffff9);
        FlushConsoleInputBuffer(hConsoleHandle);
        do {
          lpNumberOfEventsRead = aDStack_540;
          _Dest = (char *)0x1;
          BVar5 = ReadConsoleInputA(hConsoleHandle,(PINPUT_RECORD)local_210,1,lpNumberOfEventsRead);
          cVar1 = (char)local_210[0].dwCursorPosition.Y;
          if (BVar5 == 0) {
            SetConsoleMode(hConsoleHandle,uStack_33c);
            putchar(0);
            putchar(10);
            goto LAB_00415eb8;
          }
        } while (((sStack_218 != 1) || (iStack_214 == 0)) ||
                ((char)local_210[0].dwCursorPosition.Y == '\0'));
        SetConsoleMode(hConsoleHandle,uStack_33c);
        putchar((int)cVar1);
        putchar(10);
        if (cVar1 == 'r') {
          iVar3 = FUN_00412ec0();
          if (iVar3 != 0) {
            FUN_004141d0();
            SetConsoleTextAttribute(DAT_00417348,0xc);
            _Str = "KartRider is already running.";
            goto LAB_00415e59;
          }
          FUN_004141d0();
          puts("Starting KartRider...");
          lpMultiByteStr = aDStack_540;
          WideCharToMultiByte(0xfde9,0,(LPCWSTR)&DAT_00417580,-1,(LPSTR)lpMultiByteStr,0x100,
                              (LPCSTR)0x0,(LPBOOL)0x0);
          pDVar11 = aDStack_540;
          _snprintf((char *)local_210,0x200,
                    "<?xml version=\'1.0\' encoding=\'UTF-16\'?>\r\n<profile>\r\n<username>%s</username>\r\n</profile>"
                   );
          uStack_19 = 0;
          pFVar7 = fopen(&DAT_00417460,"wb");
          if (pFVar7 == (FILE *)0x0) {
            pFVar7 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
            FUN_004026d0(pFVar7,(byte *)"could not write %s\n",
                         (float10)CONCAT28((short)lpMultiByteStr,
                                           CONCAT26((short)((uint)pDVar11 >> 0x10),
                                                    CONCAT24((short)pDVar11,&DAT_00417460))));
          }
          else {
            sVar6 = strlen((char *)local_210);
            fwrite(local_210,1,sVar6,pFVar7);
            fclose(pFVar7);
          }
          ppCVar8 = &_Stack_584.lpReserved;
          for (iVar3 = 0x10; iVar3 != 0; iVar3 = iVar3 + -1) {
            *ppCVar8 = (LPSTR)0x0;
            ppCVar8 = ppCVar8 + 1;
          }
          _Stack_584.cb = 0x44;
          p_Var9 = &_Stack_594;
          for (iVar3 = 4; iVar3 != 0; iVar3 = iVar3 + -1) {
            p_Var9->hProcess = (HANDLE)0x0;
            p_Var9 = (_PROCESS_INFORMATION *)&p_Var9->hThread;
          }
          _snprintf((char *)&uStack_33c,0x124,"\"%s\" -profile:launcher",0x8000);
          uVar13 = 0;
          uVar10 = 0;
          uVar12 = 0;
          _Dest = (char *)0x0;
          uStack_219 = 0;
          BVar5 = CreateProcessA("KartRider.exe",(LPSTR)&uStack_33c,(LPSECURITY_ATTRIBUTES)0x0,
                                 (LPSECURITY_ATTRIBUTES)0x0,0,0,(LPVOID)0x0,&DAT_004171e0,
                                 &_Stack_584,&_Stack_594);
          if (BVar5 == 0) {
            _Dest = (char *)GetLastError();
            pFVar7 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
            FUN_004026d0(pFVar7,(byte *)"CreateProcess failed (%lu)\n",
                         (float10)CONCAT28(uVar13,CONCAT26(uVar12,CONCAT24(uVar10,_Dest))));
            lpNumberOfEventsRead = (LPDWORD)(uint)uVar10;
          }
          else {
            CloseHandle(_Stack_594.hThread);
            CloseHandle(_Stack_594.hProcess);
            lpNumberOfEventsRead = (LPDWORD)(uint)uVar10;
          }
        }
        else if (cVar1 == 'e') {
          iVar3 = FUN_00412ec0();
          if (iVar3 == 0) {
                    /* WARNING: Subroutine does not return */
            ExitProcess(1);
          }
          FUN_004141d0();
          SetConsoleTextAttribute(DAT_00417348,0xc);
          _Str = "Please exit KartRider and try again.";
LAB_00415e59:
          puts(_Str);
          SetConsoleTextAttribute(DAT_00417348,7);
        }
        else {
LAB_00415eb8:
          FUN_004141d0();
          puts("Invalid argument!");
        }
        puts("\nPress any key to continue");
        FUN_00414250();
      } while( true );
    }
  }
  return uVar4;
}

