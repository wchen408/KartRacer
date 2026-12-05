// rea decompile_all
// name: FUN_00414a80
// address: 0x414a80
// body: available
// range: 0x414a80-0x414c2d inclusive
// range: 0x414c30-0x414c63 inclusive
// range: 0x414c68-0x414ca9 inclusive
// range: 0x414cb0-0x414d53 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return null; other decompiler failures remain explicit.
// pseudocode: provider-specific; not original source


undefined4 FUN_00414a80(void)

{
  int iVar1;
  ulong uVar2;
  HANDLE hObject;
  FILE *pFVar3;
  undefined2 in_stack_fffffe4c;
  sockaddr local_1a8;
  WSADATA local_198;
  
  iVar1 = WSAStartup(0x202,&local_198);
  if (iVar1 == 0) {
    InitializeCriticalSection((LPCRITICAL_SECTION)&DAT_00417330);
    DAT_0041732c = socket(2,1,6);
    if (DAT_0041732c == 0xffffffff) {
      pFVar3 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
      fwrite("socket() failed\n",1,0x10,pFVar3);
    }
    else {
      local_1a8.sa_family = 2;
      local_1a8.sa_data[0] = '\0';
      local_1a8.sa_data[1] = '\0';
      local_1a8.sa_data[2] = '\0';
      local_1a8.sa_data[3] = '\0';
      local_1a8.sa_data[4] = '\0';
      local_1a8.sa_data[5] = '\0';
      local_1a8.sa_data[6] = '\0';
      local_1a8.sa_data[7] = '\0';
      local_1a8.sa_data[8] = '\0';
      local_1a8.sa_data[9] = '\0';
      local_1a8.sa_data[10] = '\0';
      local_1a8.sa_data[0xb] = '\0';
      local_1a8.sa_data[0xc] = '\0';
      local_1a8.sa_data[0xd] = '\0';
      uVar2 = inet_addr("127.0.0.1");
      local_1a8.sa_data._2_2_ = SUB42(uVar2,0);
      local_1a8.sa_data._4_2_ = SUB42(uVar2 >> 0x10,0);
      local_1a8.sa_data._0_2_ = htons(0x9990);
      iVar1 = bind(DAT_0041732c,&local_1a8,0x10);
      if (iVar1 == 0) {
        iVar1 = listen(DAT_0041732c,1);
        if (iVar1 == 0) {
          uVar2 = inet_addr("127.0.0.1");
          DAT_004171d0 = ntohl(uVar2);
          FUN_004053c0((byte *)"Load server IP : %s:%d\n",
                       (float10)CONCAT28(in_stack_fffffe4c,0x999000418556));
          hObject = CreateThread((LPSECURITY_ATTRIBUTES)0x0,0,FUN_004133c0,(LPVOID)0x0,0,
                                 (LPDWORD)0x0);
          if (hObject != (HANDLE)0x0) {
            CloseHandle(hObject);
            return 0;
          }
          pFVar3 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
          fwrite("CreateThread failed\n",1,0x14,pFVar3);
        }
        else {
          pFVar3 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
          fwrite("listen failed\n",1,0xe,pFVar3);
        }
      }
      else {
        iVar1 = WSAGetLastError();
        pFVar3 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
        FUN_004026d0(pFVar3,(byte *)"bind %s:%d failed (%d)\n",
                     (float10)CONCAT28((short)iVar1,0x999000418556));
      }
    }
  }
  else {
    pFVar3 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
    fwrite("WSAStartup failed\n",1,0x12,pFVar3);
  }
  return 0xffffffff;
}

