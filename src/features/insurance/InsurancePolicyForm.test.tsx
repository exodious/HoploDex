import { describe, expect, it, vi } from "vitest";
import { waitFor } from "@testing-library/react";
import { fireEvent, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { CommandFailure } from "../../services/tauriClient";
import { InsurancePolicyForm } from "./InsurancePolicyForm";
import type { InsurancePolicy } from "./types";
import { render, setResumedDraft } from "../../test/sessionScope";
import { currentDraft } from "../session/usePendingDraft";
import { CollectionContext } from "../app/collectionStore";
import type { CollectionState } from "../app/collectionStore";

async function fillRequired(user: ReturnType<typeof userEvent.setup>) {
  await user.type(screen.getByLabelText(/Policy name/), "Homeowner's rider");
  await user.type(screen.getByLabelText(/Policy number/), "HR-1");
  await user.type(screen.getByLabelText(/Insurance company/), "Acme");
  await user.type(screen.getByLabelText(/Coverage starts/), "2026-01-01");
  await user.type(screen.getByLabelText(/Coverage ends/), "2026-12-31");
}

/** Ticks the box and fills the four fields it opens, the limit aside. */
async function fillUnscheduled(
  user: ReturnType<typeof userEvent.setup>,
  { each = "500" }: { each?: string } = {},
) {
  await user.click(screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }));
  if (each) await user.type(screen.getByLabelText(/^Limit per firearm or accessory/), each);
  await user.click(screen.getByRole("radio", { name: /^Together/ }));
  await user.click(screen.getByRole("radio", { name: /^Not covered/ }));
  await user.click(screen.getByRole("radio", { name: /^Every location/ }));
}

describe("InsurancePolicyForm (001 FR-027, FR-036)", () => {
  it("saves a schedule-only policy while unscheduled coverage is unticked", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);

    await fillRequired(user);
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(onSubmit).toHaveBeenCalledTimes(1);
    expect(onSubmit.mock.calls[0][0].blanketCoverageLimit).toBeNull();
  });

  it("submits a limit in whole dollars, making it a blanket policy", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);

    await fillRequired(user);
    await fillUnscheduled(user);
    await user.type(screen.getByLabelText(/^Unscheduled coverage limit/), "25,000");
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(onSubmit.mock.calls[0][0].blanketCoverageLimit).toBe(25_000);
  });

  it("refuses a limit above $99,999,999 before sending, and accepts exactly that (#67)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);

    await fillRequired(user);
    await fillUnscheduled(user);
    await user.type(screen.getByLabelText(/^Unscheduled coverage limit/), "100000000");
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(screen.getByText("Enter an amount of $99,999,999 or less.")).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();

    const limit = screen.getByLabelText(/^Unscheduled coverage limit/);
    await user.clear(limit);
    await user.type(limit, "99999999");
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    expect(onSubmit.mock.calls[0][0].blanketCoverageLimit).toBe(99_999_999);
  });

  it("explains what the limit means", async () => {
    const user = userEvent.setup();
    render(<InsurancePolicyForm onSubmit={vi.fn()} />);
    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );

    expect(
      screen.getByText(/every firearm and accessory not scheduled individually/i, { exact: false }),
    ).toBeInTheDocument();
  });

  // 026 FR-013: the whole section opens at once, and typing adds nothing.
  it("opens every unscheduled field when the box is ticked, none from typing", async () => {
    const user = userEvent.setup();
    render(<InsurancePolicyForm onSubmit={vi.fn()} />);
    expect(screen.queryByRole("radio")).not.toBeInTheDocument();

    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );

    const radios = screen.getAllByRole("radio");
    expect(radios).toHaveLength(6);
    for (const radio of radios) {
      expect(radio).not.toBeChecked();
      expect(radio).toBeEnabled();
    }
    await user.type(screen.getByLabelText(/^Unscheduled coverage limit/), "1000");
    expect(screen.getAllByRole("radio")).toHaveLength(6);
  });

  // 026 US2-7, FR-001, FR-002
  it("requires all five unscheduled fields, filling none of them in", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(<InsurancePolicyForm onSubmit={onSubmit} />);
    await fillRequired(user);
    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    for (const message of [
      "Enter the unscheduled coverage limit.",
      "Enter the limit per firearm or accessory.",
      "Choose how a firearm and its mounted accessories count.",
      "Choose whether accessories not mounted on a firearm are covered.",
      "Choose where the unscheduled coverage applies.",
    ]) {
      expect(screen.getByText(message)).toBeInTheDocument();
    }
    expect(onSubmit).not.toHaveBeenCalled();
    expect(screen.getByLabelText(/^Unscheduled coverage limit/)).toHaveFocus();
  });

  // 026 FR-001
  it("refuses a limit per record above the unscheduled limit, and sends 0 as typed", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);
    await fillRequired(user);
    await fillUnscheduled(user, { each: "25000" });
    await user.type(screen.getByLabelText(/^Unscheduled coverage limit/), "10000");
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    expect(
      screen.getByText("This can't be more than the unscheduled coverage limit ($10,000)."),
    ).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();

    const each = screen.getByLabelText(/^Limit per firearm or accessory/);
    await user.clear(each);
    await user.type(each, "0");
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      blanketCoverageLimit: 10_000,
      limitPerRecord: 0,
      mountedAccessoriesShareLimit: true,
      coversUnattachedAccessories: false,
    });
  });

  it("sends no unscheduled settings once the box is unticked again", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);
    await fillRequired(user);
    await fillUnscheduled(user);
    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      blanketCoverageLimit: null,
      limitPerRecord: null,
      mountedAccessoriesShareLimit: null,
      coversUnattachedAccessories: null,
    });
  });

  // 001 US3-12
  it("shows the backend's overlap message, naming the other policy, on the start date", async () => {
    const user = userEvent.setup();
    const message =
      "These dates overlap the unscheduled coverage of Old policy (2025-01-01 to 2026-01-01).";
    const onSubmit = vi.fn().mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message,
        fieldErrors: { effectiveStartDate: message },
      }),
    );
    render(<InsurancePolicyForm onSubmit={onSubmit} />);

    await fillRequired(user);
    await fillUnscheduled(user);
    await user.type(screen.getByLabelText(/^Unscheduled coverage limit/), "1000");
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(await screen.findByText(message)).toBeInTheDocument();
  });

  it("prefills an existing schedule-only policy with the box unticked", () => {
    render(
      <InsurancePolicyForm
        initialValues={{
          coversEveryStorageLocation: null,
          storageLocationIds: [],
          id: 1,
          name: "Rider",
          policyNumber: "R-1",
          insuranceCompany: "Acme",
          companyContact: null,
          agentName: null,
          agentContact: null,
          notes: null,
          blanketCoverageLimit: null,
          limitPerRecord: null,
          mountedAccessoriesShareLimit: null,
          coversUnattachedAccessories: null,
          effectiveStartDate: "2026-01-01",
          effectiveEndDate: "2026-12-31",
          createdAt: "",
          updatedAt: "",
          isInForce: true,
          isExpired: false,
          isExpiringSoon: false,
          expiringWarning: false,
          expiredWarning: false,
        }}
        onSubmit={vi.fn()}
      />,
    );

    expect(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    ).not.toBeChecked();
    expect(screen.queryByLabelText(/^Unscheduled coverage limit/)).not.toBeInTheDocument();
  });

  // 001 US3-16
  it("submits blank notes as null", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);

    await fillRequired(user);
    await user.type(screen.getByLabelText("Notes"), "   ");
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(onSubmit.mock.calls[0][0].notes).toBeNull();
  });

  // 001 US3-16
  it("submits entered notes, keeping line breaks", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);

    await fillRequired(user);
    await user.type(
      screen.getByLabelText("Notes"),
      "Renews in January.{Enter}Ask about the rider.",
    );
    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(onSubmit.mock.calls[0][0].notes).toBe("Renews in January.\nAsk about the rider.");
  });

  // 001 US3-16
  it("prefills the notes from an existing policy", () => {
    render(
      <InsurancePolicyForm
        initialValues={{
          coversEveryStorageLocation: null,
          storageLocationIds: [],
          id: 1,
          name: "Rider",
          policyNumber: "R-1",
          insuranceCompany: "Acme",
          companyContact: null,
          agentName: null,
          agentContact: null,
          notes: "Keep the appraisal with this policy.",
          blanketCoverageLimit: null,
          limitPerRecord: null,
          mountedAccessoriesShareLimit: null,
          coversUnattachedAccessories: null,
          effectiveStartDate: "2026-01-01",
          effectiveEndDate: "2026-12-31",
          createdAt: "",
          updatedAt: "",
          isInForce: true,
          isExpired: false,
          isExpiringSoon: false,
          expiringWarning: false,
          expiredWarning: false,
        }}
        onSubmit={vi.fn()}
      />,
    );

    expect(screen.getByLabelText("Notes")).toHaveValue("Keep the appraisal with this policy.");
  });

  // 008 research.md §10, contracts/ui.md §3.
  it.each([
    ["Policy name", 200],
    ["Policy number", 200],
    ["Insurance company", 200],
    ["Company contact", 200],
    ["Agent name", 200],
    ["Agent contact", 200],
    ["Notes", 4000],
  ])("shows %s's maximum of %i at once and refuses to save", async (label, max) => {
    const user = userEvent.setup();
    const onSubmit = vi.fn().mockResolvedValue(undefined);
    render(<InsurancePolicyForm onSubmit={onSubmit} />);
    await fillRequired(user);
    const message = `${label} can be at most ${max.toLocaleString("en-US")} characters.`;

    const field = screen.getByLabelText(new RegExp(`^${label}`));
    fireEvent.change(field, { target: { value: "x".repeat(max) } });
    expect(screen.queryByText(message)).not.toBeInTheDocument();

    // Pasted text is never cut off, and the error shows before leaving the field.
    const long = "x".repeat(max + 1);
    fireEvent.change(field, { target: { value: long } });
    expect(screen.getByText(message)).toBeInTheDocument();
    expect(field).toHaveValue(long);
    expect(field).toHaveAccessibleDescription(expect.stringContaining(message));

    await user.click(screen.getByRole("button", { name: "Add policy" }));
    expect(onSubmit).not.toHaveBeenCalled();

    fireEvent.change(field, { target: { value: "x".repeat(max) } });
    expect(screen.queryByText(message)).not.toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    expect(onSubmit).toHaveBeenCalledTimes(1);
  });

  it("counts characters, after trimming, and puts no maxLength on any field", () => {
    const { container } = render(<InsurancePolicyForm onSubmit={vi.fn()} />);
    const name = screen.getByLabelText(/Policy name/);

    fireEvent.change(name, { target: { value: `  ${"\u{1F52B}".repeat(200)}  ` } });
    expect(screen.queryByText(/can be at most/)).not.toBeInTheDocument();

    expect(container.querySelectorAll("[maxlength]")).toHaveLength(0);
  });

  it("shows a count under the notes from 3,600 characters, as the error style over 4,000", () => {
    render(<InsurancePolicyForm onSubmit={vi.fn()} />);
    const notes = screen.getByLabelText("Notes");

    fireEvent.change(notes, { target: { value: "x".repeat(3599) } });
    expect(screen.queryByText(/of 4,000/)).not.toBeInTheDocument();
    fireEvent.change(notes, { target: { value: "x".repeat(3600) } });
    expect(screen.getByText("3,600 of 4,000")).toBeInTheDocument();
    fireEvent.change(notes, { target: { value: "x".repeat(4001) } });
    expect(screen.getByText("4,001 of 4,000")).toBeInTheDocument();
  });

  // 009 US2-1, 009 FR-008, contracts/ui.md §9.
  it("shows the backend's duplicate-name error at Name, moves focus there and changes no other field", async () => {
    const user = userEvent.setup();
    const message =
      "\u201cHomeowners rider\u201d is already the name of another policy. Give this one a different name, such as \u201cHomeowners rider 2026\u201d.";
    const onSubmit = vi.fn().mockRejectedValue(
      new CommandFailure({
        code: "VALIDATION_ERROR",
        message,
        fieldErrors: { name: message },
      }),
    );
    render(<InsurancePolicyForm onSubmit={onSubmit} />);
    await fillRequired(user);
    // Focus is somewhere else when the answer comes back.
    await user.click(screen.getByLabelText(/Policy number/));
    const name = screen.getByLabelText(/Policy name/);

    await user.click(screen.getByRole("button", { name: "Add policy" }));

    expect(onSubmit).toHaveBeenCalledTimes(1);
    expect(await screen.findByText(message)).toBeInTheDocument();
    expect(name).toHaveAccessibleDescription(expect.stringContaining(message));
    expect(name).toHaveAttribute("aria-invalid", "true");
    expect(name).toHaveFocus();
    // Nothing else is flagged or changed, and no banner repeats the message.
    expect(screen.getAllByText(message)).toHaveLength(1);
    expect(
      screen.getAllByRole("textbox").filter((box) => box.getAttribute("aria-invalid") === "true"),
    ).toEqual([name]);
    expect(name).toHaveValue("Homeowner's rider");
    expect(screen.getByLabelText(/Policy number/)).toHaveValue("HR-1");
    expect(screen.getByLabelText(/Insurance company/)).toHaveValue("Acme");
    expect(screen.getByLabelText(/Coverage starts/)).toHaveValue("2026-01-01");
  });

  // 009 US2-1, contracts/ui.md §9.
  it("hints that each policy needs its own name", () => {
    render(<InsurancePolicyForm onSubmit={vi.fn()} />);

    expect(screen.getByLabelText(/Policy name/)).toHaveAccessibleDescription(
      expect.stringContaining("Each policy needs its own name."),
    );
  });
});

describe("014 US1 - See Which Fields I Have Changed (the policy form)", () => {
  const saved = {
    id: 1,
    name: "Rider",
    policyNumber: "R-1",
    insuranceCompany: "Acme",
    companyContact: null,
    agentName: null,
    agentContact: null,
    notes: null,
    coversEveryStorageLocation: true,
    storageLocationIds: [],
    blanketCoverageLimit: 1250,
    limitPerRecord: 1250,
    mountedAccessoriesShareLimit: false,
    coversUnattachedAccessories: true,
    effectiveStartDate: "2026-01-01",
    effectiveEndDate: "2026-12-31",
    createdAt: "",
    updatedAt: "",
    isInForce: true,
    isExpired: false,
    isExpiringSoon: false,
    expiringWarning: false,
    expiredWarning: false,
  };

  it("marks a changed end date, compares a date typed differently as the same, and reverts it (014 US1-9, Edge Cases)", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(<InsurancePolicyForm initialValues={saved} onSubmit={onSubmit} />);
    const save = screen.getByRole("button", { name: "Save changes" });
    expect(save).toHaveAttribute("aria-disabled", "true");

    const end = screen.getByLabelText(/^Coverage ends/);
    await user.clear(end);
    await user.type(end, "12/31/2026");
    expect(screen.queryByText("Changed")).not.toBeInTheDocument();

    await user.clear(end);
    await user.type(end, "2027-06-30");
    expect(screen.getByText("Changed")).toBeInTheDocument();
    expect(save).not.toHaveAttribute("aria-disabled");
    await user.click(screen.getByRole("button", { name: "Revert Coverage ends to “2026-12-31”" }));
    expect(end).toHaveValue("2026-12-31");
    expect(save).toHaveAttribute("aria-disabled", "true");
    expect(onSubmit).not.toHaveBeenCalled();
  });

  // 026 FR-018: a policy from before the upgrade has no limit per record.
  it("asks an upgraded policy for what it never recorded on its next save", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(
      <InsurancePolicyForm
        initialValues={{
          ...saved,
          coversEveryStorageLocation: null,
          limitPerRecord: null,
          mountedAccessoriesShareLimit: null,
          coversUnattachedAccessories: false,
        }}
        onSubmit={onSubmit}
      />,
    );
    expect(screen.getByLabelText(/^Limit per firearm or accessory/)).toHaveValue("");
    expect(screen.getByRole("radio", { name: /^Separate/ })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: /^Together/ })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: /^Not covered/ })).toBeChecked();

    await user.type(screen.getByLabelText("Agent name"), "Pat");
    await user.click(screen.getByRole("button", { name: "Save changes" }));

    expect(screen.getByText("Enter the limit per firearm or accessory.")).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("compares the unscheduled limit in whole dollars (014 FR-002)", async () => {
    const user = userEvent.setup();
    render(<InsurancePolicyForm initialValues={saved} onSubmit={vi.fn()} />);
    const limit = screen.getByLabelText(/^Unscheduled coverage limit/);
    await user.clear(limit);
    await user.type(limit, "01250");
    expect(screen.queryByText("Changed")).not.toBeInTheDocument();
  });
});

// 029 FR-007: where the unscheduled coverage applies.
describe("InsurancePolicyForm where it applies (029 FR-007)", () => {
  const places = {
    storageLocations: {
      locations: [
        { id: 1, name: "Cabin", notes: null },
        { id: 2, name: "Home", notes: null },
        { id: 3, name: "Storage unit", notes: null },
      ],
      unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
    },
    refresh: vi.fn().mockResolvedValue(undefined),
  } as unknown as CollectionState;

  function renderForm(onSubmit = vi.fn().mockResolvedValue(undefined)) {
    render(
      <CollectionContext.Provider value={places}>
        <InsurancePolicyForm onSubmit={onSubmit} />
      </CollectionContext.Provider>,
    );
    return onSubmit;
  }

  async function fillAllButWhere(user: ReturnType<typeof userEvent.setup>) {
    await fillRequired(user);
    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );
    await user.type(screen.getByLabelText(/^Unscheduled coverage limit/), "1000");
    await user.type(screen.getByLabelText(/^Limit per firearm or accessory/), "500");
    await user.click(screen.getByRole("radio", { name: /^Separate/ }));
    await user.click(screen.getByRole("radio", { name: /^Covered/ }));
  }

  it("offers two cards with nothing chosen, and a list of locations only for the second", async () => {
    const user = userEvent.setup();
    renderForm();
    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );

    const every = screen.getByRole("radio", { name: /^Every location/ });
    const chosen = screen.getByRole("radio", { name: /^Only chosen locations/ });
    expect(every).not.toBeChecked();
    expect(chosen).not.toBeChecked();
    expect(screen.queryByRole("button", { name: /^Locations/ })).not.toBeInTheDocument();
    await user.click(chosen);
    expect(screen.getByRole("button", { name: /^Locations/ })).toBeInTheDocument();
    await user.click(every);
    expect(screen.queryByRole("button", { name: /^Locations/ })).not.toBeInTheDocument();
  });

  it("refuses to save until it is said where it applies, and then until a location is chosen", async () => {
    const user = userEvent.setup();
    const onSubmit = renderForm();
    await fillAllButWhere(user);
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    expect(screen.getByText("Choose where the unscheduled coverage applies.")).toBeInTheDocument();

    await user.click(screen.getByRole("radio", { name: /^Only chosen locations/ }));
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    expect(screen.getByText("Choose at least one location.")).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("sends every location with no list, or the chosen ones by id", async () => {
    const user = userEvent.setup();
    const onSubmit = renderForm();
    await fillAllButWhere(user);

    await user.click(screen.getByRole("radio", { name: /^Only chosen locations/ }));
    await user.click(screen.getByRole("button", { name: /^Locations/ }));
    await user.click(await screen.findByRole("menuitemcheckbox", { name: "Home" }));
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Cabin" }));
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: /^Locations/ })).toHaveTextContent("Cabin, Home");
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(1));
    expect(onSubmit.mock.calls[0][0]).toMatchObject({
      coversEveryStorageLocation: false,
      storageLocationIds: [1, 2],
    });

    await user.click(screen.getByRole("radio", { name: /^Every location/ }));
    await user.click(screen.getByRole("button", { name: "Add policy" }));
    await waitFor(() => expect(onSubmit).toHaveBeenCalledTimes(2));
    expect(onSubmit.mock.calls[1][0]).toMatchObject({
      coversEveryStorageLocation: true,
      storageLocationIds: [],
    });
  });

  it("lists the chosen names on its one line while they fit", async () => {
    const user = userEvent.setup();
    renderForm();
    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );
    await user.click(screen.getByRole("radio", { name: /^Only chosen locations/ }));
    await user.click(screen.getByRole("button", { name: /^Locations/ }));
    for (const name of ["Cabin", "Home", "Storage unit"]) {
      await user.click(await screen.findByRole("menuitemcheckbox", { name }));
    }
    await user.keyboard("{Escape}");
    expect(screen.getByRole("button", { name: /^Locations/ })).toHaveTextContent(
      "Cabin, Home, Storage unit",
    );
  });

  it("shows an upgraded policy's missing choice as nothing chosen, and asks on the next save", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(
      <CollectionContext.Provider value={places}>
        <InsurancePolicyForm
          initialValues={{
            id: 1,
            name: "Old blanket",
            policyNumber: "OB-1",
            insuranceCompany: "Acme",
            companyContact: null,
            agentName: null,
            agentContact: null,
            notes: null,
            blanketCoverageLimit: 5_000,
            limitPerRecord: 1_000,
            mountedAccessoriesShareLimit: false,
            coversUnattachedAccessories: true,
            coversEveryStorageLocation: null,
            storageLocationIds: [],
            effectiveStartDate: "2026-01-01",
            effectiveEndDate: "2026-12-31",
            createdAt: "",
            updatedAt: "",
            isInForce: true,
            isExpired: false,
            isExpiringSoon: false,
            expiringWarning: false,
            expiredWarning: false,
          }}
          onSubmit={onSubmit}
        />
      </CollectionContext.Provider>,
    );
    expect(screen.getByRole("radio", { name: /^Every location/ })).not.toBeChecked();
    expect(screen.getByRole("radio", { name: /^Only chosen locations/ })).not.toBeChecked();
    await user.type(screen.getByLabelText("Agent name"), "Pat");
    await user.click(screen.getByRole("button", { name: "Save changes" }));
    expect(screen.getByText("Choose where the unscheduled coverage applies.")).toBeInTheDocument();
    expect(onSubmit).not.toHaveBeenCalled();
  });
});

vi.mock("../locations/storageLocationService", () => ({
  createStorageLocation: () => Promise.resolve({ id: 9, name: "Safe room", notes: null }),
  updateStorageLocation: vi.fn(),
}));

/** Saves the reopened dialog, and waits for it to go. */
async function saveNewLocation(user: ReturnType<typeof userEvent.setup>) {
  const dialog = screen.getByRole("dialog", { name: "Add storage location" });
  await user.click(within(dialog).getByRole("button", { name: "Add storage location" }));
  await waitFor(() =>
    expect(screen.queryByRole("dialog", { name: "Add storage location" })).not.toBeInTheDocument(),
  );
}

/** Types in the storage location dialog that is on top. */
async function typeNewLocation(user: ReturnType<typeof userEvent.setup>) {
  const dialog = await screen.findByRole("dialog", { name: "Add storage location" });
  await user.type(within(dialog).getByLabelText(/^Name/), "Safe room");
  await user.type(within(dialog).getByLabelText("Notes"), "Behind the stairs");
}

/** The storage location dialog a resumed form opened on top of itself. */
async function expectNewLocationReopened() {
  const dialog = await screen.findByRole("dialog", { name: "Add storage location" });
  expect(within(dialog).getByLabelText(/^Name/)).toHaveValue("Safe room");
  expect(within(dialog).getByLabelText("Notes")).toHaveValue("Behind the stairs");
}

// #491: input typed in "New storage location…" is kept with this form.
describe("InsurancePolicyForm with a new storage location typed on top (003 FR-039)", () => {
  const places = {
    storageLocations: {
      locations: [
        { id: 1, name: "Cabin", notes: null },
        { id: 9, name: "Safe room", notes: null },
      ],
      unassigned: { firearmCount: 0, accessoryCount: 0, value: 0 },
    },
    refresh: vi.fn(),
  } as unknown as CollectionState;
  const form = (
    <CollectionContext.Provider value={places}>
      <InsurancePolicyForm onSubmit={vi.fn()} />
    </CollectionContext.Provider>
  );

  it("keeps it with the form's draft, and reopens it on resume", async () => {
    const user = userEvent.setup();
    const { unmount } = render(form);
    await user.click(
      screen.getByRole("checkbox", { name: "This policy has unscheduled coverage" }),
    );
    await user.click(screen.getByRole("radio", { name: /^Only chosen locations/ }));
    await user.click(screen.getByRole("button", { name: /^Locations/ }));
    await user.click(await screen.findByRole("menuitem", { name: "New storage location…" }));
    await typeNewLocation(user);

    const draft = currentDraft();
    expect(draft).toMatchObject({ kind: "policy", mode: "add", label: "New insurance policy" });
    const values = JSON.stringify(draft?.values);
    expect(values).toContain("Safe room");
    expect(values).toContain("Behind the stairs");
    expect(draft?.values).toMatchObject({ appliesWhere: "chosen" });

    unmount();
    setResumedDraft(draft);
    render(form);
    await expectNewLocationReopened();
    expect(currentDraft()).toEqual(draft);

    await saveNewLocation(user);
    expect(screen.getByRole("button", { name: /^Locations/ })).toHaveTextContent("Safe room");
    setResumedDraft(null);
  });

  it("keeps it for a policy with nothing changed beneath", async () => {
    const user = userEvent.setup();
    const saved = {
      id: 7,
      name: "Collector Floater",
      policyNumber: "CF-100",
      insuranceCompany: "Acme Mutual",
      companyContact: null,
      agentName: null,
      agentContact: null,
      notes: null,
      blanketCoverageLimit: 1000,
      limitPerRecord: 500,
      mountedAccessoriesShareLimit: false,
      coversUnattachedAccessories: true,
      coversEveryStorageLocation: false,
      storageLocationIds: [1],
      effectiveStartDate: "2026-01-01",
      effectiveEndDate: "2027-01-01",
    } as unknown as InsurancePolicy;
    const edit = (
      <CollectionContext.Provider value={places}>
        <InsurancePolicyForm initialValues={saved} onSubmit={vi.fn()} />
      </CollectionContext.Provider>
    );
    const { unmount } = render(edit);
    expect(currentDraft()).toBeNull();
    await user.click(screen.getByRole("button", { name: /^Locations/ }));
    await user.click(await screen.findByRole("menuitem", { name: "New storage location…" }));
    await typeNewLocation(user);

    const draft = currentDraft();
    expect(draft).toMatchObject({ kind: "policy", mode: "edit", targetId: 7 });
    expect(JSON.stringify(draft?.values)).toContain("Behind the stairs");

    unmount();
    setResumedDraft(draft);
    render(edit);
    await expectNewLocationReopened();
    await saveNewLocation(user);
    expect(screen.getByRole("button", { name: /^Locations/ })).toHaveTextContent("Safe room");
    setResumedDraft(null);
  });

  it("opens a draft kept before the two new values as before", () => {
    setResumedDraft({
      formVersion: 3,
      kind: "policy",
      mode: "add",
      targetId: null,
      label: "New insurance policy",
      values: { notes: "Kept earlier" },
    });
    render(form);
    expect(screen.getByLabelText(/^Notes/)).toHaveValue("Kept earlier");
    expect(screen.queryByRole("dialog", { name: "Add storage location" })).not.toBeInTheDocument();
    setResumedDraft(null);
  });
});
