@decorators[0]
def feature(items):
    with (open('a') as first, open('b') as second):
        values = list(items)
    for item in *items, *values:
        pass
