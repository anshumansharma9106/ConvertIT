import { describe, expect, it } from "vitest";
import { formatBytes } from "./format";

describe("formatBytes", () => {
  it("shows small sizes in bytes", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(450)).toBe("450 B");
    expect(formatBytes(1023)).toBe("1023 B");
  });

  it("shows kilobyte sizes without a trailing zero", () => {
    expect(formatBytes(1024)).toBe("1 KB");
    expect(formatBytes(450 * 1024)).toBe("450 KB");
  });

  it("shows megabyte and gigabyte sizes", () => {
    expect(formatBytes(2.5 * 1024 * 1024)).toBe("2.5 MB");
    expect(formatBytes(1.8 * 1024 * 1024)).toBe("1.8 MB");
    expect(formatBytes(3 * 1024 * 1024 * 1024)).toBe("3 GB");
  });

  it("rounds large sizes and rolls over to terabytes", () => {
    expect(formatBytes(150 * 1024 * 1024)).toBe("150 MB");
    expect(formatBytes(1024 * 1024 * 1024 * 1024)).toBe("1 TB");
    expect(formatBytes(1024 * 1024 * 1024 * 1024 * 3)).toBe("3 TB");
  });

  it("returns a clear label when the size is not available", () => {
    expect(formatBytes(null)).toBe("Unknown size");
    expect(formatBytes(-1)).toBe("Unknown size");
    expect(formatBytes(Number.NaN)).toBe("Unknown size");
  });
});
