SECTIONS {
  .espressif.metadata 0 (INFO) :
  {
    KEEP(*(.espressif.metadata));
  }

  /* Xtensa disassembly/debugger hint sections.
   * These sections help objdump and gdb correctly distinguish between
   * code and embedded data (padding, literals, jump tables).
   * Without them, disassemblers may misinterpret data bytes as
   * bogus instructions (e.g., DSP/vector ops that don't exist on ESP32).
   *
   * These are ELF-only sections (address 0, not loaded to flash).
   * See: https://github.com/apache/nuttx/pull/16255
   */
  .xt.prop 0 :
  {
    KEEP(*(.xt.prop .gnu.linkonce.prop.*))
  }

  .xt.lit 0 :
  {
    KEEP(*(.xt.lit .gnu.linkonce.p.*))
  }
}
