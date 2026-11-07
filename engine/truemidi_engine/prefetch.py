"""Download all models once so the first transcription is fast:  python -m truemidi_engine.prefetch [small|medium|large]"""
import sys


def main():
    sizes = sys.argv[1:] or ["medium"]
    from . import muscriptor_backend, separation
    for size in sizes:
        print(f"MuScriptor {size}…", flush=True)
        try:
            muscriptor_backend.load_model(size)
            print("  ok")
        except Exception as exc:
            print(f"  failed: {exc}\n  -> accept the license on Hugging Face and run `hf auth login`")
    print("Beat tracker…", flush=True)
    try:
        import torch
        from muscriptor.utils.beats import detect_grid
        try:
            detect_grid(torch.zeros(1, 16000 * 4), 16000)
        except Exception:
            pass  # silence has no beats; we only needed the download
        print("  ok")
    except Exception as exc:
        print(f"  skipped: {exc}")
    print("Demucs (classic engine)…", flush=True)
    try:
        separation.load_model()
        print("  ok")
    except Exception as exc:
        print(f"  failed: {exc}")


if __name__ == "__main__":
    main()
