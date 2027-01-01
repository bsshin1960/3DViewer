import multiprocessing, os, sys

def _quick(argv):
    args = list(argv)
    status = None
    if "--status" in args:
        i = args.index("--status")
        if i + 1 < len(args):
            status = args[i + 1]
            del args[i:i + 2]
        else:
            del args[i]
    if not args:
        return 1
    src = os.path.abspath(args[0])
    dst = os.path.abspath(args[1]) if len(args) > 1 else os.path.splitext(src)[0] + ".pdf"
    def write_status(text):
        if not status:
            return
        try:
            with open(status, "w", encoding="utf-8") as f:
                f.write(text)
        except OSError:
            pass
    try:
        from step3dpdf.options import Options
        from step3dpdf.convert import convert
        opt = Options()
        for env in ("LOCALAPPDATA", "APPDATA"):
            base = os.environ.get(env)
            if not base:
                continue
            for folder in ("STEP_3D_PDF_변환기", "3D PDF 변환기"):
                p = os.path.join(base, folder, "settings.json")
                if os.path.isfile(p):
                    try:
                        o = Options.from_json(open(p, encoding="utf-8").read())
                        o.user_views, o.part_colors, o.title = [], {}, ""
                        o.open_password, o.master_password, o.restrict = "", "", False
                        o.check()
                        opt = o
                    except Exception:
                        pass
                    break
        write_status("0.05\n파일을 읽는 중")
        convert(src, dst, opt, progress=lambda f, m: write_status(f"{f:.3f}\n{m}"))
        write_status("1.000\n완료")
        return 0
    except Exception as e:
        write_status(f"ERR\n{e}")
        return 1

if __name__ == "__main__":
    multiprocessing.freeze_support()
    if "--quick" in sys.argv[1:]:
        i = sys.argv.index("--quick")
        sys.exit(_quick(sys.argv[i + 1:]))
    from step3dpdf.gui import run
    sys.exit(run(next((a for a in sys.argv[1:] if os.path.isfile(a)), None)))
