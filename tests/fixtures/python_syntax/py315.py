lazy import service
lazy from package import client

def feature(rows):
    flattened = [*row for row in rows]
    unique = {*row for row in rows}
    merged = {**row for row in rows}
    streamed = (*row for row in rows)
    match flattened:
        case [+1, *rest]:
            return rest
