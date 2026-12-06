import "@testing-library/jest-dom/vitest";
import React from "react";
import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { ImpactV4Card } from "../components/ContractWhaleMonitor.jsx";
import { normalizeContractWhaleSignal } from "../api/contractWhale.js";

afterEach(cleanup);

function impact(overrides = {}) {
  return normalizeContractWhaleSignal({ id: "v4-causal", symbol: "BTC", multiHorizonImpact: {
    forecastVersion: "cwm_impact_v4_2_hybrid_calibration_v2", horizons: [],
    tradePlan: { referencePrice: 75321, eventHigh: 99999, confirmationPrice: 88888 },
    ...overrides,
  }}).multiHorizonImpact;
}

describe("V4 forecast availability", () => {
  it.each([
    {},
    { outcomeAvailabilityPolicy: "evaluated_by_event_v1" },
    { outcomeAvailabilityPolicy: "evaluated_by_event_v1", referenceAvailabilityPolicy: "future_version" },
  ])("hides historical numeric forecasts with missing or unknown policy %j", (policy) => {
    render(<ImpactV4Card item={{ multiHorizonImpact: impact(policy) }} />);
    expect(screen.getByTestId("impact-v4-card-unverified")).toHaveTextContent("历史预测时间口径未核实");
    expect(screen.queryByTestId("impact-v4-card")).not.toBeInTheDocument();
    expect(screen.queryByText(/75,321|99,999|88,888/)).not.toBeInTheDocument();
  });

  it("retains explicit policies without treating them as validation", () => {
    const value = impact({ outcomeAvailabilityPolicy: "evaluated_by_event_v1", referenceAvailabilityPolicy: "received_by_event_v1" });
    expect(value.outcomeAvailabilityPolicy).toBe("evaluated_by_event_v1");
    expect(value.referenceAvailabilityPolicy).toBe("received_by_event_v1");
    render(<ImpactV4Card item={{ multiHorizonImpact: value }} />);
    expect(screen.getByTestId("impact-v4-card-unvalidated")).toHaveTextContent("样本外验证未完成");
    expect(screen.queryByText(/75,321|99,999|88,888/)).not.toBeInTheDocument();
  });

  it("accepts the corresponding snake case fields without upgrading missing data", () => {
    const value = impact({ outcome_availability_policy: "evaluated_by_event_v1", reference_availability_policy: "received_by_event_v1" });
    expect(value.outcomeAvailabilityPolicy).toBe("evaluated_by_event_v1");
    expect(value.referenceAvailabilityPolicy).toBe("received_by_event_v1");
  });
});
