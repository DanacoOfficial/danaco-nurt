def main():
    print(add(1, 2))


def add(a, b=1):
    return a + b


async def fetch(url):
    return await url
