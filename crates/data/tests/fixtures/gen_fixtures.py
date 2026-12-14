import datetime
import sys

import pandas as pd
import pyreadstat

out = sys.argv[1] if len(sys.argv) > 1 else "."

SPSS_EPOCH_TO_UNIX = 12219379200
SAS_EPOCH_TO_UNIX = 315619200

dates = [datetime.date(1960, 1, 1), datetime.date(1999, 12, 31), None, datetime.date(2000, 2, 29)]
stamps = [
    datetime.datetime(1960, 1, 1, 0, 0, 1),
    datetime.datetime(2001, 9, 9, 1, 46, 40),
    None,
    datetime.datetime(1959, 12, 31, 23, 59, 59),
]


def unix_seconds(value):
    if value is None:
        return None
    if isinstance(value, datetime.datetime):
        return int((value - datetime.datetime(1970, 1, 1)).total_seconds())
    return (value - datetime.date(1970, 1, 1)).days * 86400


def frame(epoch_offset, day_unit):
    born = [None if d is None else unix_seconds(d) + epoch_offset for d in dates]
    if day_unit:
        born = [None if b is None else b // 86400 for b in born]
    seen = [None if s is None else unix_seconds(s) + epoch_offset for s in stamps]
    return pd.DataFrame(
        {
            "id": [1.0, 2.0, 3.0, 4.0],
            "score": [1.5, None, 3.25, -4.0],
            "name": ["alpha", "beta", "", "delta"],
            "sex": [1.0, 2.0, 1.0, None],
            "born": pd.array(born, dtype="Float64").astype("float64"),
            "seen": pd.array(seen, dtype="Float64").astype("float64"),
        }
    )


labels = {"id": "Identifier", "score": "A score", "name": "Name", "sex": "Sex of person"}
value_labels = {"sex": {1: "male", 2: "female"}}

spss = frame(SPSS_EPOCH_TO_UNIX, False)
spss_formats = {"born": "DATE11", "seen": "DATETIME20"}
pyreadstat.write_sav(
    spss,
    f"{out}/sample.sav",
    file_label="Sample file",
    column_labels=labels,
    variable_value_labels=value_labels,
    variable_format=spss_formats,
)
pyreadstat.write_sav(
    spss,
    f"{out}/sample.zsav",
    file_label="Sample file",
    column_labels=labels,
    variable_value_labels=value_labels,
    variable_format=spss_formats,
    compress=True,
)

sas = frame(SAS_EPOCH_TO_UNIX, True)
sas["seen"] = frame(SAS_EPOCH_TO_UNIX, False)["seen"]
pyreadstat.write_sas7bdat(
    sas,
    f"{out}/sample.sas7bdat",
    file_label="Sample file",
    column_labels=labels,
    variable_format={"born": "DATE9", "seen": "DATETIME20"},
)


def rle_compress(row):
    out = bytearray()
    literal = bytearray()

    def flush():
        while literal:
            if len(literal) > 16:
                take = min(len(literal), 32)
                code = 0x90 | (take - 17)
            else:
                take = len(literal)
                code = 0x80 | (take - 1)
            out.append(code)
            out.extend(literal[:take])
            del literal[:take]

    i = 0
    while i < len(row):
        run = 1
        while i + run < len(row) and row[i + run] == row[i]:
            run += 1
        byte = row[i]
        if byte == 0 and run >= 2:
            flush()
            run = min(run, 17)
            out.append(0xF0 | (run - 2))
        elif byte == 0x20 and run >= 3:
            flush()
            run = min(run, 17)
            out.append(0xE0 | (run - 2))
        elif run >= 3:
            flush()
            run = min(run, 18)
            out.append(0xC0 | (run - 3))
            out.append(byte)
        else:
            literal.append(byte)
            run = 1
        i += run
    flush()
    return bytes(out)


def compress_sas7bdat(source, target):
    import struct

    data = bytearray(open(source, "rb").read())
    header_size, page_size = struct.unpack_from("<II", data, 200)
    page0 = bytearray(data[header_size : header_size + page_size])
    pointer_count = struct.unpack_from("<H", page0, 36)[0]
    rows_at = 40 + pointer_count * 24

    def subheader(index):
        offset, length = struct.unpack_from("<QQ", page0, 40 + index * 24)
        return offset, length

    row_offset, row_length = subheader(0)
    text_offset, text_length = subheader(3)
    row_len = struct.unpack_from("<Q", page0, row_offset + 40)[0]
    total_rows = struct.unpack_from("<Q", page0, row_offset + 48)[0]
    marker = b"SASYZCRL"
    marker_at = 20
    page0[text_offset + marker_at : text_offset + marker_at + 8] = marker
    struct.pack_into(
        "<HHH", page0, row_offset + row_length - 118, 0, marker_at - 8, len(marker)
    )
    struct.pack_into("<H", page0, 32, 0)
    struct.pack_into("<H", page0, 34, pointer_count)
    struct.pack_into("<H", page0, 36, pointer_count)

    rows = [
        bytes(page0[rows_at + n * row_len : rows_at + (n + 1) * row_len])
        for n in range(total_rows)
    ]
    page1 = bytearray(page_size)
    struct.pack_into("<HHH", page1, 32, 0, total_rows, total_rows)
    end = page_size
    for n, row in enumerate(rows):
        packed = rle_compress(row)
        end -= len(packed)
        page1[end : end + len(packed)] = packed
        struct.pack_into("<QQBB", page1, 40 + n * 24, end, len(packed), 4, 1)

    header = bytearray(data[:header_size])
    struct.pack_into("<Q", header, 208, 2)
    open(target, "wb").write(bytes(header) + bytes(page0) + bytes(page1))


compress_sas7bdat(f"{out}/sample.sas7bdat", f"{out}/sample_rle.sas7bdat")
