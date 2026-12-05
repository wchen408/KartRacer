// rea decompile_all
// name: FUN_00411ae0
// address: 0x411ae0
// body: available
// range: 0x411ae0-0x411b19 inclusive
// range: 0x411b20-0x411b3c inclusive
// range: 0x411b40-0x412b05 inclusive
// non_contiguous: true
// provider: Ghidra 12.2 (ghidra)
// analysis_profile: aeca87655413b72cac9c25d3bdcb7fa0c9a10a560db8df8f95afd8affa2e2776
// limitations: Ghidra Program checkpoint mode is enabled (REA_GHIDRA_CHECKPOINT_DIR). Opening the same target/profile automatically restores saved analysis, names, comments and types; no separate save or restore tool is needed. Restored analysis is retained state, not a fresh discovery.; REA saves initial completed analysis and metadata changes on normal close (close_binary in MCP). A failed save retains the live session for close retry. Cancellation or process failure can lose changes after the last successful save; unfinished initial auto-analysis is not resumable.; The live project is a temporary working copy. Checkpoints persist in REA_GHIDRA_CHECKPOINT_DIR; source executables and caller-selected source projects are not modified.; Default-space addresses use lowercase 0x-prefixed hexadecimal; other address spaces use <percent-encoded-space>:0x<hex>.; Ghidra Listing reports a terminal call at 0x411cf3 to 0x4110f8 MSVCRT.DLL::puts (external=false, thunk=true, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Ghidra Listing reports a terminal call at 0x41232f to 0x414d60 FUN_00414d60 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Ghidra Listing reports a terminal call at 0x412653 to 0x411830 FUN_00411830 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Ghidra Listing reports a terminal call at 0x4128e1 to 0x411730 FUN_00411730 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Ghidra Listing reports a terminal call at 0x412b01 to 0x413510 FUN_00413510 (external=false, thunk=false, hasNoReturn=false); fallthrough is excluded by Ghidra's flow model. The reason for the terminal flow is not established by this observation.; Restored owned Program /Users/t/.gemini/antigravity/scratch/kartrider-rs/re_evidence/ghidra_cache/c5e5d4f4f298623950e8ad2f5a31cb0c2a2eae1631f1ed8c47025f53941e4242/program-d8b682ea-d515-4964-b0e2-19e54aee4e2c.gzf (SHA-256 3b70dcbebd0b2eab75b823ec14ed257289c19e5a665f7cab22dc1117af74c8bb); auto-analysis was not rerun.; macOS sessions require a matching executable Ghidra native decompiler; REA checks for it but does not build native components or change Gatekeeper quarantine state.; Known provider defect ghidra-9996 (jump-table-flow-references-omitted): Ghidra 12.2 can omit jump-table flow references and emit incorrect decompiler output for clang -O0 x86-64 switches whose case labels start above zero. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/9996 is closed by c93917a622211349998f641de54cfdbe0e0e5bee, milestone 12.2.1, which is not yet released. This limitation is recorded for parsed 12.2 releases whose patch is below 12.2.1, including a zero patch and a suffix, and clears on 12.2.1. REA's verified switch lane compiles with -O2 and does not cover this shape.; Known provider defect ghidra-10154 (jump-table-unrecovered-function-truncated): Ghidra 12.2 leaves an aarch64 switch unrecovered when it is a byte-offset bounded by and-0xff. The function body stops at the indirect branch. Upstream issue https://github.com/NationalSecurityAgency/ghidra/issues/10154 is open and names a Swift -O swift-enum switch; it has no fix commit and no milestone. REA reproduced the unrecovered jump table on the exact 12.2 build with an AArch64 ELF object of that instruction shape. A compare-bounded byte table still recovers. This record stays on every admitted build until a release is known to clear it.; Pseudocode is Ghidra decompiler output, not original source and not text-equivalent to Hopper output.; External functions and functions without an analyzable body return n
// limitations_truncated: true; decompile-index.json keeps the complete list
// pseudocode: provider-specific; not original source


void __cdecl FUN_00411ae0(int *param_1)

{
  undefined4 *puVar1;
  undefined4 uVar2;
  byte bVar3;
  undefined1 uVar4;
  uint uVar5;
  int iVar6;
  uint uVar7;
  FILE *pFVar8;
  char *pcVar9;
  void *extraout_ECX;
  void *this;
  void *extraout_ECX_00;
  void *this_00;
  wchar_t *pwVar10;
  undefined2 uVar11;
  undefined1 uVar12;
  undefined4 local_128;
  int local_124;
  int local_120;
  wchar_t local_11c [6];
  wchar_t local_110 [128];
  
  uVar5 = FUN_00412c40(param_1);
  iVar6 = 0;
  if (DAT_00417440 == 0) {
    do {
      uVar7 = FUN_00412fc0((&PTR_s_PqGetRecommandChatServerInfo_0041a4c0)[iVar6]);
      (&DAT_00417360)[iVar6] = uVar7;
      iVar6 = iVar6 + 1;
    } while (iVar6 != 0x36);
    DAT_00417440 = 1;
  }
  iVar6 = 0;
  while (uVar5 != (&DAT_00417360)[iVar6]) {
    iVar6 = iVar6 + 1;
    if (iVar6 == 0x36) {
      return;
    }
  }
  switch(iVar6) {
  case 0:
    FUN_00413ca0((int *)local_110,(byte *)"PrGetRecommandChatServerInfo");
    FUN_00414140((undefined4 *)local_110,10);
    FUN_004148a0((undefined4 *)local_110);
    return;
  default:
    goto switchD_00411b36_caseD_1;
  case 2:
    FUN_00412d20(param_1,(undefined2 *)&DAT_00417604,0x40);
    FUN_00413ca0((int *)local_110,(byte *)"SpRpRenameRidPacket");
    break;
  case 3:
    pFVar8 = fopen("item.txt","r");
    if (pFVar8 == (FILE *)0x0) {
      pFVar8 = (FILE *)(*(code *)PTR_FUN_004171c0)(2);
      fwrite("item.txt not found -- no items will be granted\n",1,0x2f,pFVar8);
      FUN_00413510();
      return;
    }
    while (pcVar9 = fgets((char *)local_110,0x100,pFVar8), pcVar9 != (char *)0x0) {
      iVar6 = FUN_00405430((char)local_110,0xd0);
      if ((iVar6 == 3) && (local_124 < local_120)) {
        iVar6 = local_124;
        do {
          uVar2 = local_128;
          FUN_00413ca0((int *)local_11c,(byte *)"LoRpGetRiderItemPacket");
          FUN_00413be0((int *)local_11c,1);
          FUN_00413be0((int *)local_11c,1);
          FUN_00413be0((int *)local_11c,1);
          FUN_00413b50((int *)local_11c,(short)uVar2);
          uVar11 = (undefined2)iVar6;
          iVar6 = iVar6 + 1;
          FUN_00413b50((int *)local_11c,uVar11);
          FUN_00413b50((int *)local_11c,1);
          FUN_00413ee0((int *)local_11c,0);
          FUN_00413ee0((int *)local_11c,0);
          FUN_00413b50((int *)local_11c,0xffff);
          FUN_00413b50((int *)local_11c,0);
          FUN_004148a0((undefined4 *)local_11c);
        } while (iVar6 < local_120);
      }
    }
    fclose(pFVar8);
    FUN_00413510();
    return;
  case 5:
    DAT_0041730c = FUN_00412b20(param_1);
    DAT_0041730e = FUN_00412b20(param_1);
    DAT_00417310 = FUN_00412b20(param_1);
    DAT_00417312 = FUN_00412b20(param_1);
    DAT_00417314 = FUN_00412b20(param_1);
    DAT_00417316 = FUN_00412b20(param_1);
    FUN_00412b20(param_1);
    DAT_00417318 = FUN_00412b20(param_1);
    FUN_00412b20(param_1);
    DAT_0041731a = FUN_00412b20(param_1);
    FUN_00412b20(param_1);
    DAT_0041731c = FUN_00412b20(param_1);
    FUN_00412b20(param_1);
    DAT_0041731e = FUN_00412b20(param_1);
    DAT_00417322 = FUN_00412b20(param_1);
    DAT_00417324 = FUN_00412b20(param_1);
    FUN_00412b20(param_1);
    DAT_00417326 = FUN_00412b20(param_1);
    FUN_00411730();
    return;
  case 6:
    FUN_00412b80(param_1);
    FUN_00412b80(param_1);
    FUN_00412d20(param_1,local_110,0x40);
    pwVar10 = local_11c;
    iVar6 = wcscmp(local_110,(wchar_t *)&DAT_00417604);
    uVar4 = 0xf0;
    uVar12 = 0x8b;
    if (iVar6 == 0) {
      FUN_00413ca0((int *)pwVar10,(byte *)"PrGetRiderInfo");
      iVar6 = 0x13;
      FUN_00413ee0((int *)pwVar10,1);
      FUN_00413e20((int *)pwVar10,DAT_00417600);
      FUN_00413f60((int *)pwVar10,(short *)&DAT_00417580);
      FUN_00413f60((int *)pwVar10,(short *)&DAT_00417604);
      FUN_00413a30((undefined4 *)pwVar10,"3C 9A 17 43");
      do {
        FUN_00413b50((int *)pwVar10,0);
        iVar6 = iVar6 + -1;
      } while (iVar6 != 0);
      iVar6 = 8;
      FUN_00413ee0((int *)pwVar10,0);
      FUN_00413f60((int *)pwVar10,(short *)&DAT_004185c0);
      FUN_00413be0((int *)pwVar10,DAT_0041768c);
      FUN_00414140((undefined4 *)pwVar10,0x1c);
      FUN_00413b50((int *)pwVar10,DAT_00417684);
      FUN_00413b50((int *)pwVar10,DAT_00417686);
      FUN_00413b50((int *)pwVar10,0);
      do {
        FUN_00413be0((int *)pwVar10,0);
        iVar6 = iVar6 + -1;
      } while (iVar6 != 0);
      goto LAB_00411d1c;
    }
    goto LAB_0041267d;
  case 7:
    pwVar10 = local_110;
    uVar4 = 0xb;
    uVar12 = 0x8c;
LAB_0041267d:
    FUN_00413ca0((int *)pwVar10,(byte *)CONCAT22(0x41,CONCAT11(uVar12,uVar4)));
    FUN_00413ee0((int *)pwVar10,0);
LAB_00411d1c:
    FUN_004148a0((undefined4 *)pwVar10);
    return;
  case 8:
    uVar4 = 0x22;
    uVar12 = 0x8c;
    goto LAB_00412072;
  case 9:
    DAT_00417309 = 0;
    goto LAB_00412638;
  case 10:
    DAT_00417309 = 5;
LAB_00412638:
    FUN_00411830();
    return;
  case 0xb:
    FUN_00412d20(param_1,local_110,0x40);
    iVar6 = wcscmp(local_110,(wchar_t *)&DAT_00417604);
    DAT_00417309 = -(iVar6 != 0) & 3;
    FUN_00411830();
    return;
  case 0xc:
    FUN_00413ca0((int *)local_110,(byte *)"RmSlotDataPacket");
    FUN_00413e20((int *)local_110,DAT_00417600);
    FUN_00414140((undefined4 *)local_110,0xc);
    FUN_00413f60((int *)local_110,(short *)&DAT_00417604);
    FUN_00414140((undefined4 *)local_110,3);
    FUN_00413be0((int *)local_110,DAT_0041768c);
    FUN_00414140((undefined4 *)local_110,0x38e);
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0xd:
    DAT_004176c0 = FUN_00412b20(param_1);
    DAT_004176c2 = FUN_00412ce0(param_1);
    FUN_00412ce0(param_1);
    DAT_004176c3 = FUN_00412ce0(param_1);
    FUN_00412d20(param_1,(undefined2 *)&DAT_004176c4,0x40);
    FUN_00412d20(param_1,local_110,0x40);
    FUN_00412d20(param_1,(undefined2 *)&DAT_00417744,0x40);
    DAT_004177c4 = FUN_00412b20(param_1);
    DAT_004177c6 = FUN_00412b20(param_1);
    FUN_004116a0();
    FUN_00413ca0((int *)local_11c,(byte *)"RmNotiMyRoomInfoPacket");
    FUN_00413b50((int *)local_11c,DAT_004176c0);
    FUN_00413ee0((int *)local_11c,DAT_004176c2);
    FUN_00413ee0((int *)local_11c,0);
    FUN_00413ee0((int *)local_11c,DAT_004176c3);
    FUN_00413f60((int *)local_11c,(short *)&DAT_004176c4);
    FUN_00413f60((int *)local_11c,(short *)&DAT_004185c0);
    FUN_00413f60((int *)local_11c,(short *)&DAT_00417744);
    FUN_00413b50((int *)local_11c,DAT_004177c4);
    FUN_00413b50((int *)local_11c,DAT_004177c6);
    FUN_004148a0((undefined4 *)local_11c);
    return;
  case 0xe:
    FUN_00413ca0((int *)local_110,(byte *)"ChRpSecedeMyRoomPacket");
    FUN_00413ee0((int *)local_110,1);
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0xf:
    DAT_00417304 = FUN_00412b80(param_1);
    uVar4 = 0x7b;
    goto LAB_004123ad;
  case 0x10:
    uVar4 = 0x8b;
LAB_004123ad:
    FUN_00413ca0((int *)local_110,(byte *)CONCAT22(0x41,CONCAT11(0x8c,uVar4)));
    FUN_00413be0((int *)local_110,DAT_00417304);
LAB_00411ecf:
    pwVar10 = local_110;
    FUN_00413ee0((int *)pwVar10,0);
    goto LAB_00411d1c;
  case 0x11:
    DAT_00417840 = FUN_00412ce0(param_1);
    DAT_00417842 = FUN_00412b20(param_1);
    DAT_00417308 = 1;
    goto LAB_00412314;
  case 0x12:
    uVar5 = FUN_00412c40(param_1);
    uVar4 = FUN_00412ce0(param_1);
    FUN_00413ca0((int *)local_110,(byte *)"LoRpGetTrackRankPacket");
    FUN_00413e20((int *)local_110,uVar5);
    FUN_00413ee0((int *)local_110,uVar4);
    break;
  case 0x13:
    DAT_00417840 = FUN_00412ce0(param_1);
    DAT_00417842 = FUN_00412b20(param_1);
    DAT_00417844 = FUN_00412c40(param_1);
    DAT_00417848 = FUN_00412ce0(param_1);
    FUN_004053c0((byte *)"StartTimeAttack: %u / %d / %u / %u\n",
                 (float10)CONCAT28((short)DAT_00417844,
                                   CONCAT26(DAT_00417842 >> 0xf,
                                            CONCAT24(DAT_00417842,(uint)DAT_00417840))));
    DAT_00417308 = 3;
LAB_00412314:
    FUN_00414d60();
    return;
  case 0x14:
    FUN_00412b20(param_1);
    FUN_00412ce0(param_1);
    FUN_00412b80(param_1);
    FUN_00413ca0((int *)local_110,(byte *)"SpRpLotteryPacket");
    FUN_00413a30((undefined4 *)local_110,
                 "05 00 00 00 00 00 00 00 FF FF FF FF 00 00 00 00 00 00 00 00 00 00 00");
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0x15:
    FUN_00413ca0((int *)local_110,(byte *)"PrGetRiderTaskContext");
    break;
  case 0x16:
    FUN_00413ca0((int *)local_110,(byte *)"SpRpGetGiftCountPacket");
    break;
  case 0x17:
    iVar6 = 4;
    FUN_00413ca0((int *)local_110,(byte *)"PrRsbPacket");
    do {
      FUN_00413be0((int *)local_110,0);
      iVar6 = iVar6 + -1;
    } while (iVar6 != 0);
    goto LAB_00411d57;
  case 0x18:
    iVar6 = 0;
    DAT_00417300 = FUN_00412ce0(param_1);
    FUN_00413ca0((int *)local_110,(byte *)"PrStartRiderSchool");
    FUN_00413ee0((int *)local_110,1);
    FUN_00413880((int *)local_110,2);
    FUN_00413880((int *)local_110,2);
    FUN_00413880((int *)local_110,1);
    FUN_00413880((int *)local_110,1);
    FUN_00413880((int *)local_110,0);
    this = extraout_ECX;
    do {
      puVar1 = &DAT_0041a5a0 + iVar6;
      iVar6 = iVar6 + 1;
      FUN_00413860(this,local_110,*puVar1);
      this = extraout_ECX_00;
    } while (iVar6 != 0x1d);
    FUN_00413880((int *)local_110,0);
    FUN_00413860(this_00,local_110,0x3fc00000);
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0x1a:
    FUN_00413ca0((int *)local_110,(byte *)"PrRequestExtradata");
    FUN_00413b50((int *)local_110,0);
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0x1b:
    uVar4 = 0x98;
    uVar12 = 0x8d;
    goto LAB_0041209d;
  case 0x1c:
    FUN_00413ca0((int *)local_110,(byte *)"ChRequestChStaticReplyPacket");
    FUN_00413a30((undefined4 *)local_110,
                 "01 EE 00 00 00 53 00 3B 32 B9 EF 06 00 00 00 02 06 00 00 00 6E 00 6F 0076 00 69 00 63 00 65 00 03 0B 00 00 00 72 00 6F 00 6F 00 6B 00 69 00 6500 49 00 6E 00 74 00 72 00 6F 00 04 06 00 00 00 72 00 6F 00 6F 00 6B 0069 00 65 00 05 03 00 00 00 6C 00 76 00 33 00 06 03 00 00 00 6C 00 76 0032 00 07 03 00 00 00 6C 00 76 00 31 00 06 00 00 00 01 00 06 00 00 00 6E00 6F 00 76 00 69 00 63 00 65 00 02 FF FF FF FF 02 00 0B 00 00 00 72 006F 00 6F 00 6B 00 69 00 65 00 49 00 6E 00 74 00 72 00 6F 00 03 FF FF FFFF 03 00 06 00 00 00 72 00 6F 00 6F 00 6B 00 69 00 65 00 04 FF FF FF FF04 00 03 00 00 00 6C 00 76 00 33 00 05 FF FF FF FF 05 00 03 00 00 00 6C00 76 00 32 00 06 FF FF FF FF 06 00 03 00 00 00 6C 00 76 00 31 00 07 FFFF FF FF"
                );
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0x1d:
    uVar4 = 0xa3;
    uVar12 = 0x90;
LAB_0041209d:
    FUN_00413ca0((int *)local_110,(byte *)CONCAT22(0x41,CONCAT11(uVar12,uVar4)));
    FUN_00413ee0((int *)local_110,0);
    break;
  case 0x1e:
    uVar4 = 0xb4;
    uVar12 = 0x90;
    goto LAB_00412072;
  case 0x1f:
    uVar4 = 199;
    uVar12 = 0x90;
LAB_00412072:
    FUN_00413ca0((int *)local_110,(byte *)CONCAT22(0x41,CONCAT11(uVar12,uVar4)));
    bVar3 = 0;
LAB_00411e82:
    FUN_00413be0((int *)local_110,(uint)bVar3);
    break;
  case 0x20:
    FUN_00413ca0((int *)local_110,(byte *)"SpRpRemainTcCashPacket");
    FUN_00413e20((int *)local_110,99);
    FUN_00413e20((int *)local_110,0);
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0x21:
    FUN_00413ca0((int *)local_110,(byte *)"SpRepBuyItemPacket");
    FUN_00413a30((undefined4 *)local_110,
                 "01 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00");
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0x22:
    FUN_00413ca0((int *)local_110,(byte *)"PrGetCurrentRid");
    break;
  case 0x23:
    FUN_00413ca0((int *)local_110,(byte *)"PrGetMyCouponList");
    break;
  case 0x24:
    iVar6 = 3;
    FUN_00413ca0((int *)local_110,(byte *)"SpRpGetGiftListIncomingPacket");
    do {
      FUN_00413be0((int *)local_110,0);
      iVar6 = iVar6 + -1;
    } while (iVar6 != 0);
    goto LAB_00411d57;
  case 0x25:
    FUN_00413ca0((int *)local_110,(byte *)"SpRpGetGiftListReceivedPacket");
    break;
  case 0x26:
    iVar6 = 3;
    FUN_00413ca0((int *)local_110,(byte *)"RmRpClearCareerListPacket");
    do {
      FUN_00413be0((int *)local_110,0);
      iVar6 = iVar6 + -1;
    } while (iVar6 != 0);
    goto LAB_00411d57;
  case 0x27:
    FUN_00413ca0((int *)local_110,(byte *)"PrCareerCompleteCheckPacket");
    break;
  case 0x28:
    FUN_00413ca0((int *)local_110,(byte *)"PrCareerRegisterPacket");
    break;
  case 0x29:
    FUN_00413ca0((int *)local_110,(byte *)"RmOwnerEmblemPacket");
    FUN_00413be0((int *)local_110,1);
    bVar3 = 1;
    goto LAB_00411e82;
  case 0x2a:
    DAT_00417684 = FUN_00412b20(param_1);
    DAT_00417686 = FUN_00412b20(param_1);
    FUN_00413ca0((int *)local_110,(byte *)"RmRpUpdateMainEmblemPacket");
    FUN_00413ee0((int *)local_110,1);
    goto LAB_00411ecf;
  case 0x2b:
    FUN_00413ca0((int *)local_110,(byte *)"SpRpQueryCoupon");
    bVar3 = 1;
    goto LAB_00411e82;
  case 0x2c:
    FUN_00413ca0((int *)local_110,(byte *)"PrShopCashPage");
    FUN_00413f60((int *)local_110,L"https://ripay.nexon.com/Payment/Index");
    FUN_004148a0((undefined4 *)local_110);
    return;
  case 0x2d:
    FUN_00413ca0((int *)local_110,(byte *)"SpRepEnterShopPacket");
    break;
  case 0x2e:
    FUN_00413ca0((int *)local_110,(byte *)"SpRepLeaveShopPacket");
    break;
  case 0x2f:
    FUN_00413ca0((int *)local_110,(byte *)"SpRpLucconBalance");
    break;
  case 0x30:
    bVar3 = FUN_00412ce0(param_1);
    FUN_00413ca0((int *)local_110,(byte *)"PrChannelSwitch");
    FUN_00413be0((int *)local_110,0);
    FUN_00413be0((int *)local_110,bVar3 - 1);
    goto LAB_00411d88;
  case 0x31:
    FUN_00413ca0((int *)local_110,(byte *)"PrChannelMoveIn");
    FUN_00413ee0((int *)local_110,1);
LAB_00411d88:
    pwVar10 = local_110;
    FUN_00413920((int *)pwVar10,DAT_004171d0,0x9990);
    goto LAB_00411d1c;
  case 0x32:
    iVar6 = 4;
    FUN_00413ca0((int *)local_110,(byte *)"ChGetRoomListReplyPacket");
    do {
      FUN_00413be0((int *)local_110,0);
      iVar6 = iVar6 + -1;
    } while (iVar6 != 0);
LAB_00411d57:
    FUN_004148a0((undefined4 *)local_110);
switchD_00411b36_caseD_1:
    return;
  case 0x33:
    FUN_00413ca0((int *)local_110,(byte *)"PrCheckPassword");
    break;
  case 0x34:
    pwVar10 = local_110;
    FUN_00413ca0((int *)pwVar10,(byte *)"PrServerTime");
    FUN_00413a30((undefined4 *)pwVar10,"4F 9E 00 00");
    goto LAB_00411d1c;
  case 0x35:
    if (2000000 < DAT_00417688) {
      DAT_00417688 = 2000000;
    }
    FUN_00411630();
    iVar6 = 0x12;
    FUN_00411680();
    FUN_00411650();
    FUN_00413ca0((int *)local_110,(byte *)"PrLogin");
    FUN_00413be0((int *)local_110,0);
    FUN_00413a30((undefined4 *)local_110,"4F 9E 00 00");
    FUN_00413e20((int *)local_110,DAT_00417600);
    FUN_00413f60((int *)local_110,(short *)&DAT_00417580);
    FUN_00413ee0((int *)local_110,0xff);
    FUN_00413ee0((int *)local_110,0);
    FUN_00413ee0((int *)local_110,0);
    FUN_00413be0((int *)local_110,0);
    FUN_00413ee0((int *)local_110,0);
    FUN_00413be0((int *)local_110,0x545fffff);
    FUN_00413e20((int *)local_110,DAT_00417690);
    do {
      FUN_00413be0((int *)local_110,0);
      iVar6 = iVar6 + -1;
    } while (iVar6 != 0);
    FUN_004148a0((undefined4 *)local_110);
    puts("Login...OK");
    return;
  }
  FUN_00413be0((int *)local_110,0);
  FUN_004148a0((undefined4 *)local_110);
  return;
}

