def feature(*args: *Ts):
    try:
        return tuple[*Ts]
    except* ValueError as errors:
        handle(errors)
