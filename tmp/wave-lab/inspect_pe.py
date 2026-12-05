"""Read the direct DLL imports from a Windows PE executable."""
from pathlib import Path
import struct
import sys


def imports(path):
    data = Path(path).read_bytes()
    pe = struct.unpack_from('<I', data, 0x3c)[0]
    sections, optional_size = struct.unpack_from('<H12xH', data, pe + 6)
    optional = pe + 24
    magic = struct.unpack_from('<H', data, optional)[0]
    directories = optional + (112 if magic == 0x20b else 96)
    import_rva = struct.unpack_from('<I', data, directories + 8)[0]
    table = optional + optional_size

    def offset(rva):
        for index in range(sections):
            virtual_size, address, size, raw = struct.unpack_from('<IIII', data, table + index * 40 + 8)
            if address <= rva < address + max(size, virtual_size):
                return raw + rva - address
        raise ValueError(f'Unmapped RVA {rva:x}')

    position = offset(import_rva)
    result = []
    while any(data[position:position + 20]):
        name_rva = struct.unpack_from('<I', data, position + 12)[0]
        start = offset(name_rva)
        end = data.index(0, start)
        result.append(data[start:end].decode('ascii'))
        position += 20
    return sorted(set(result), key=str.lower)


if __name__ == '__main__':
    print('\n'.join(imports(sys.argv[1])))
