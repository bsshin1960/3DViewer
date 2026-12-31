import multiprocessing, os, sys
if __name__ == "__main__":
    multiprocessing.freeze_support()
    from step3dpdf.gui import run
    sys.exit(run(next((a for a in sys.argv[1:] if os.path.isfile(a)), None)))
