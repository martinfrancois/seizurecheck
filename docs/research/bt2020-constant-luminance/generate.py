#!/usr/bin/env python3
"""Regenerate CL table certificates and continuous-reference vectors with Python 3.10+."""

import argparse
import csv
import hashlib
import json
import struct
from decimal import Decimal as D, ROUND_FLOOR, ROUND_HALF_UP, localcontext
from fractions import Fraction as F
from pathlib import Path

Q28 = 1 << 28
Q40 = 1 << 40
ENTRIES = 65_537
FACTOR_ORDER = ("Nb", "Pb", "Nr", "Pr")
PINS = {
    "f": "a286272e7a591ef143b2a3e87f4aa72eea1d4912b4d4234f41701014e502e303",
    "h": "a821c6b86fdfb2c402942061e74fc81a83af690e25c1ab3662626c9a374b3da9",
}


def require(condition, value, expectation):
    if not condition:
        raise ValueError(f'cannot verify numerical evidence "{value}": {expectation}')


def nearest(value):
    return int(value.to_integral_value(rounding=ROUND_HALF_UP))


def distance_to_half(value):
    return abs(value - value.to_integral_value(rounding=ROUND_FLOOR) - D(".5"))


def smooth_constants(precision):
    lower, upper = D(0), D(".1")
    for _ in range(precision * 4):
        middle = (lower + upper) / 2
        if middle ** D(".55") - D(".55") * middle - D(".1") > 0:
            upper = middle
        else:
            lower = middle
    beta = (lower + upper) / 2
    return 1 + D("5.5") * beta, beta


def curves(alpha, beta):
    def forward(value):
        value = max(D(0), value)
        if value < beta:
            return D("4.5") * value
        return alpha * value ** D(".45") - (alpha - 1)

    def inverse(value):
        value = max(D(0), value)
        if value < D("4.5") * beta:
            return value / D("4.5")
        return ((value + alpha - 1) / alpha) ** (D(20) / 9)

    return forward, inverse


def generate_tables(precision, previous=None):
    with localcontext() as context:
        context.prec = precision
        alpha, beta = smooth_constants(precision)
        forward, inverse = curves(alpha, beta)
        tables, operands, statistics = {}, {}, {}
        for name, function in (("f", forward), ("h", inverse)):
            integers, saved_operands = [], []
            minimum, maximum_difference = D(1), D(0)
            closest_index = None
            for index in range(ENTRIES):
                operand = Q28 * function(D(index) / 32768)
                rounded = nearest(operand)
                require(0 <= rounded < 2**32, index, "expected a u32 table entry")
                require(not integers or rounded >= integers[-1], index,
                        "expected nondecreasing entries")
                integers.append(rounded)
                distance = distance_to_half(operand)
                if distance < minimum:
                    minimum, closest_index = distance, index
                if previous is None:
                    saved_operands.append(operand)
                else:
                    require(rounded == previous["tables"][name][index], f"{name}[{index}]",
                            "expected the same integer at 60 and 80 digits")
                    maximum_difference = max(
                        maximum_difference, abs(operand - previous["operands"][name][index])
                    )
            tables[name], operands[name] = integers, saved_operands
            statistics[name] = {
                "minimum_half_integer_distance": minimum,
                "closest_index": closest_index,
                "maximum_scaled_60_80_difference": maximum_difference if previous else None,
            }
        factors = {
            "Nb": forward(D(".9407")), "Pb": 1 - forward(D(".0593")),
            "Nr": forward(D(".7373")), "Pr": 1 - forward(D(".2627")),
        }
        rounded_factors = {name: nearest(value * Q40) for name, value in factors.items()}
        if previous:
            require(rounded_factors == previous["coefficients"], "coefficients",
                    "expected the same Q40 values at both precisions")
        return {
            "alpha": alpha, "beta": beta, "tables": tables, "operands": operands,
            "statistics": statistics, "coefficients": rounded_factors,
            "coefficient_half_integer_distances": {
                name: distance_to_half(value * Q40) for name, value in factors.items()
            },
            "derivative_residual": D("4.5") - D(".45") * alpha * beta ** D("-.55"),
            "continuity_residual": D("4.5") * beta - forward(beta),
        }


def compare_forward(x, alpha, ordinate):
    power_base = (ordinate + alpha - 1) / alpha
    if power_base < 0:
        return 1
    difference = x**9 - power_base**20
    return (difference > 0) - (difference < 0)


def compare_inverse(x, alpha, ordinate):
    if ordinate < 0:
        return 1
    difference = ((x + alpha - 1) / alpha)**20 - ordinate**9
    return (difference > 0) - (difference < 0)


def certify_tables(generated):
    with localcontext() as context:
        context.prec = 80
        denominator = 10**50
        center = int(generated["beta"] * denominator)
    beta_lower, beta_upper = F(center - 1, denominator), F(center + 1, denominator)

    def root_sign(beta):
        return beta**11 - ((11 * beta + 2) / 20)**20

    require(0 < beta_lower < beta_upper < F(".1"), "beta bracket",
            "expected the interval where the small-root equation is increasing")
    require(root_sign(beta_lower) < 0 < root_sign(beta_upper), "beta bracket",
            "expected opposite signs proved with exact rational powers")
    alpha_lower = 1 + F(11, 2) * beta_lower
    alpha_upper = 1 + F(11, 2) * beta_upper
    for name in ("f", "h"):
        for index, rounded in enumerate(generated["tables"][name]):
            x = F(index, 32768)
            lower, upper = F(2 * rounded - 1, 2 * Q28), F(2 * rounded + 1, 2 * Q28)
            knee_lower, knee_upper = beta_lower, beta_upper
            if name == "h":
                knee_lower, knee_upper = F(9, 2) * beta_lower, F(9, 2) * beta_upper
            require(x < knee_lower or x > knee_upper, index,
                    "expected a grid node outside the isolated knee interval")
            if x < knee_lower:
                exact = F(9, 2) * x if name == "f" else F(2, 9) * x
                inside = lower < exact < upper
            else:
                # f decreases with alpha below one; h increases there.
                amin, amax = (alpha_upper, alpha_lower) if x < 1 else (alpha_lower, alpha_upper)
                compare = compare_forward
                if name == "h":
                    amin, amax, compare = amax, amin, compare_inverse
                inside = compare(x, amin, lower) > 0 and compare(x, amax, upper) < 0
            require(inside, f"{name}[{index}]", "expected strict containment in the rounding bin")
    for name, x, complement in (
        ("Nb", F(".9407"), False), ("Pb", F(".0593"), True),
        ("Nr", F(".7373"), False), ("Pr", F(".2627"), True),
    ):
        rounded = generated["coefficients"][name]
        lower, upper = F(2 * rounded - 1, 2 * Q40), F(2 * rounded + 1, 2 * Q40)
        if complement:
            lower, upper = 1 - upper, 1 - lower
        require(compare_forward(x, alpha_upper, lower) > 0
                and compare_forward(x, alpha_lower, upper) < 0, name,
                "expected strict containment in the Q40 rounding bin")
    return {
        "beta_interval": [beta_lower, beta_upper],
        "alpha_interval": [alpha_lower, alpha_upper],
        "certified_table_entries": 2 * ENTRIES, "certified_coefficients": 4,
    }


def reference_vectors(precision):
    with localcontext() as context:
        context.prec = precision
        alpha, beta = smooth_constants(precision)
        f, h = curves(alpha, beta)
        kr, kb, kg = D(".2627"), D(".0593"), D(".678")
        nb, pb, nr, pr = f(1 - kb), 1 - f(kb), f(1 - kr), 1 - f(kr)
        rows, operands = [], []
        minimum_margin = D(1)
        for bits in range(8, 17):
            for range_name in ("full", "narrow"):
                maximum, scale = 2**bits - 1, 2**(bits - 8)
                if range_name == "full":
                    offset, span, center, chroma_span = 0, maximum, 2**(bits - 1), maximum
                else:
                    offset, span, center, chroma_span = 16 * scale, 219 * scale, 128 * scale, 224 * scale

                def code(value):
                    return min(maximum, max(0, nearest(value)))

                def forward(rgb):
                    r, g, b = rgb
                    rp, bp = f(r), f(b)
                    yp = f(r if r == g == b else kr * r + kg * g + kb * b)
                    cb = (bp - yp) / (2 * (nb if bp <= yp else pb))
                    cr = (rp - yp) / (2 * (nr if rp <= yp else pr))
                    # Exact endpoint identities preserve full-range half-code ties.
                    if rgb == (1, 1, 0):
                        cb = D("-.5")
                    if rgb == (0, 0, 1):
                        cb = D(".5")
                    if rgb == (0, 1, 1):
                        cr = D("-.5")
                    if rgb == (1, 0, 0):
                        cr = D(".5")
                    return tuple(code(v) for v in (
                        offset + span * yp, center + chroma_span * cb, center + chroma_span * cr
                    ))

                cases = []
                for label, rgb in (
                    ("black", (0, 0, 0)), ("blue", (0, 0, 1)), ("green", (0, 1, 0)),
                    ("cyan", (0, 1, 1)), ("red", (1, 0, 0)), ("magenta", (1, 0, 1)),
                    ("yellow", (1, 1, 0)), ("white", (1, 1, 1)),
                ):
                    cases.append((label, forward(tuple(map(D, rgb))), "forward_nominal_linear_RGB"))
                for label, value in (
                    ("f_knee_below", beta - D(2)**-20), ("f_knee", beta),
                    ("f_knee_above", beta + D(2)**-20),
                ):
                    cases.append((label, forward((value, value, value)), "forward_nominal_linear_RGB"))
                knee = int((offset + span * D("4.5") * beta).to_integral_value(rounding=ROUND_FLOOR))
                for label, y in (("h_knee_below", knee), ("h_knee_above", knee + 1)):
                    cases.append((label, (y, center, center), "stored_YC"))
                middle = nearest(D(offset) + D(span) / 2)
                for cb, cr in ((-1, -1), (-1, 1), (1, -1), (1, 1), (0, 0)):
                    cases.append((f"chroma_{cb:+d}_{cr:+d}", (middle, center + cb, center + cr), "stored_YC"))
                for label, codes in (
                    ("stored_all_max", (maximum, maximum, maximum)),
                    ("stored_high_Y_low_C", (maximum, 0, 0)),
                    ("stored_high_Y_high_Cb_low_Cr", (maximum, maximum, 0)),
                    ("stored_high_Y_low_Cb_high_Cr", (maximum, 0, maximum)),
                    ("stored_low_Y_high_C", (0, maximum, maximum)),
                    ("stored_all_zero", (0, 0, 0)), ("stored_low_Y_neutral_C", (0, center, center)),
                ):
                    cases.append((label, codes, "stored_YC"))
                for label, codes, origin in cases:
                    y = (D(codes[0]) - offset) / span
                    cb, cr = ((D(c) - center) / chroma_span for c in codes[1:])
                    rp = y + 2 * (nr if cr <= 0 else pr) * cr
                    bp = y + 2 * (nb if cb <= 0 else pb) * cb
                    green = (h(y) - kr * h(rp) - kb * h(bp)) / kg
                    raw = tuple(offset + span * v for v in (max(D(0), rp), f(green), max(D(0), bp)))
                    minimum_margin = min(minimum_margin, *(distance_to_half(v) for v in raw))
                    rows.append((bits, range_name, label, origin, *codes, *(code(v) for v in raw)))
                    operands.extend(raw)
        return rows, operands, minimum_margin


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-dir", type=Path, required=True,
                        help="empty external temporary directory for numerical artifacts")
    args = parser.parse_args()
    output = args.output_dir.resolve()
    repository = Path(__file__).resolve().parents[3]
    require(not output.is_relative_to(repository), output,
            "choose a temporary directory outside the repository")
    require(not output.exists() or (output.is_dir() and not any(output.iterdir())), output,
            "choose an empty output directory")
    output.mkdir(parents=True, exist_ok=True)

    low = generate_tables(60)
    high = generate_tables(80, low)
    certificate = certify_tables(high)
    hashes = {}
    for name in ("f", "h"):
        payload = b"".join(struct.pack("<I", value) for value in high["tables"][name])
        digest = hashlib.sha3_256(payload).hexdigest()
        require(digest == PINS[name], name, "expected the independently pinned SHA3-256 digest")
        filename = f"{name}-q28.u32le.bin"
        (output / filename).write_bytes(payload)
        hashes[filename] = digest
    low_rows, low_operands, _ = reference_vectors(60)
    rows, operands, margin = reference_vectors(80)
    require(rows == low_rows and len(rows) == 450, "reference vectors",
            "expected all 450 inputs and RGB triples to agree across precisions")
    with localcontext() as context:
        context.prec = 100
        vector_difference = max(abs(a - b) for a, b in zip(low_operands, operands))
    with (output / "vectors.csv").open("w", newline="") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(("bits", "range", "case", "origin", "Y", "Cb", "Cr", "expected_R", "expected_G", "expected_B"))
        writer.writerows(rows)
    receipt = {
        "precisions": [60, 80], "table_sha3_256": hashes,
        "coefficients_q40": high["coefficients"], "certificate": certificate,
        "statistics_60": low["statistics"], "statistics_80": high["statistics"],
        "alpha_80": high["alpha"], "beta_80": high["beta"],
        "derivative_residual_80": high["derivative_residual"],
        "continuity_residual_80": high["continuity_residual"],
        "coefficient_half_integer_distances": high["coefficient_half_integer_distances"],
        "vector_count": len(rows), "vector_minimum_half_integer_distance": margin,
        "vector_maximum_unrounded_60_80_difference": vector_difference,
        "generator_sha3_256": hashlib.sha3_256(Path(__file__).read_bytes()).hexdigest(),
    }
    (output / "receipt.json").write_text(json.dumps(receipt, indent=2, default=str) + "\n")
    print(json.dumps({"table_sha3_256": hashes, "vector_count": len(rows)}, indent=2))


if __name__ == "__main__":
    main()
