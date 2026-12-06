"""Render already computed public aggregate tables; never query or infer data."""
from __future__ import annotations

import csv
from pathlib import Path


METRICS = ('horizon_sec', 'n', 'messages', 'independent_cases', 'complete',
           'evaluable', 'pending', 'unknown', 'denominator_status',
           'identity_unknown_messages', 'primary_rate',
           'primary_rate_all_cases_lower_bound', 'mfe_mean_usd', 'mae_mean_usd',
           'mfe_observations', 'mae_observations', 'lead_mean_ms', 'lead_observations', 'clock_kind')
PAPER_FIELDS = ('policy', 'delay_ms', 'split') + METRICS
ACTUAL_STRATA_FIELDS = ('horizon_sec', 'split', 'direction', 'behavior_type', 'source_coverage',
                        'n', 'evaluable', 'pending', 'unknown', 'primary_rate',
                        'mfe_mean_usd', 'mae_mean_usd', 'clock_kind', 'denominator_status')
STRATA_FIELDS = ('policy', 'delay_ms', 'split', 'direction', 'basis',
                 'prior_volatility_band', 'behavior_type', 'source_coverage',
                 'n', 'evaluable', 'unknown', 'pending', 'primary_rate')


def _csv(path: Path, fields: tuple[str, ...], rows: list[dict]) -> None:
    with path.open('x', encoding='utf-8-sig', newline='') as stream:
        writer = csv.DictWriter(stream, fieldnames=fields)
        writer.writeheader()
        writer.writerows({field: row.get(field) for field in fields} for row in rows)


def _cell(value: object) -> str:
    if value is None:
        return '未知'
    return str(value).replace('|', '\\|').replace('\r', ' ').replace('\n', ' ')


def write_horizon_exports(report: dict, output: Path) -> None:
    """Use the JSON cohorts verbatim; nulls stay blank in CSV and unknown in prose."""
    paper = []
    for cohort in report['paper']:
        for horizon in cohort['horizons']:
            row = {field: cohort.get(field) for field in PAPER_FIELDS[:3]}
            row.update({field: horizon.get(field) for field in METRICS})
            paper.append(row)
    actual = [{field: row.get(field) for field in METRICS}
              for row in report['actual_receipts']['horizons']]
    _csv(output / 'paper-horizons.csv', PAPER_FIELDS, paper)
    _csv(output / 'actual-receipt-horizons.csv', METRICS, actual)
    _csv(output / 'strata.csv', STRATA_FIELDS, report['strata'])
    _csv(output / 'actual-receipt-strata.csv', ACTUAL_STRATA_FIELDS, report['actual_receipts']['strata'])
    text = ['# 三期限观察对照', '',
            '状态：尚未验证。MFE/MAE是已观察顺向/逆向空间，不是利润或可兑现收益。',
            '空值保持未知；未成熟为pending，缺路径为unknown。模拟观察不算真实提醒。', '',
            '## 真实送达后', '',
            '| 期限秒 | 消息 | 独立案例 | 可评价 | pending | unknown | MFE美元 | MAE美元 | 首次顺向500等待毫秒 | 分母状态 |',
            '|---|---|---|---|---|---|---|---|---|---|']
    actual_keys = ('horizon_sec', 'messages', 'independent_cases', 'evaluable',
                   'pending', 'unknown', 'mfe_mean_usd', 'mae_mean_usd', 'lead_mean_ms', 'denominator_status')
    text.extend('| ' + ' | '.join(_cell(row.get(key)) for key in actual_keys) + ' |' for row in actual)
    text += ['', '## 模拟延迟观察', '',
             '| 规则 | 延迟毫秒 | 时间分区 | 期限秒 | 案例 | 完整 | pending | unknown | MFE美元 | MAE美元 | 首次顺向500等待毫秒 |',
             '|---|---|---|---|---|---|---|---|---|---|---|']
    paper_keys = ('policy', 'delay_ms', 'split', 'horizon_sec', 'n', 'complete',
                  'pending', 'unknown', 'mfe_mean_usd', 'mae_mean_usd', 'lead_mean_ms')
    text.extend('| ' + ' | '.join(_cell(row.get(key)) for key in paper_keys) + ' |' for row in paper)
    text += ['', '三期限共用各自JSON的案例批次；不按事后结果挑选新样本。',
             '覆盖、缺失原因与区间详情保留在report.json。模拟行为/来源分层见strata.csv；真实送达分层见actual-receipt-strata.csv，旧缺失不回填。',
             '500美元首次触及的等待时间仅为观察时差，不是可交易提前量或预测。', '']
    (output / 'horizon-tables.md').write_text('\n'.join(text), encoding='utf-8')
