import { describe, expect, it, vi } from "vitest";
import { useState } from "react";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { MultiSelect } from "./MultiSelect";

const OPTIONS = [
  { value: "1", label: "Cabin" },
  { value: "2", label: "Home" },
  { value: "3", label: "Safe deposit box" },
];

function Harness({
  onSubmit = () => {},
  onAction,
}: {
  onSubmit?: () => void;
  onAction?: () => void;
}) {
  const [values, setValues] = useState<string[]>([]);
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <MultiSelect
        label="Locations"
        values={values}
        onValuesChange={setValues}
        options={OPTIONS}
        placeholder="Choose locations"
        action={onAction ? { label: "New storage location…", onSelect: onAction } : undefined}
      />
      <button type="submit">Save</button>
    </form>
  );
}

describe("MultiSelect (029 research.md §6)", () => {
  it("shows its placeholder, then the checked names on one line, in the options' order", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    const trigger = screen.getByRole("button", { name: "Locations" });
    expect(trigger).toHaveTextContent("Choose locations");

    await user.click(trigger);
    await user.click(await screen.findByRole("menuitemcheckbox", { name: "Home" }));
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Cabin" }));

    expect(trigger).toHaveTextContent("Cabin, Home");
    expect(screen.getByRole("menuitemcheckbox", { name: "Cabin" })).toBeChecked();
    expect(screen.getByRole("menuitemcheckbox", { name: "Safe deposit box" })).not.toBeChecked();
  });

  it("keeps the list open while choices are toggled, and Escape closes it", async () => {
    const user = userEvent.setup();
    render(<Harness />);
    await user.click(screen.getByRole("button", { name: "Locations" }));
    await user.click(await screen.findByRole("menuitemcheckbox", { name: "Cabin" }));
    expect(screen.getByRole("menu")).toBeInTheDocument();
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Cabin" }));
    expect(screen.getByRole("menuitemcheckbox", { name: "Cabin" })).not.toBeChecked();

    await user.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
    expect(screen.getByRole("button", { name: "Locations" })).toHaveFocus();
  });

  it("toggles the focused choice on Enter and does not submit the form", async () => {
    const user = userEvent.setup();
    const onSubmit = vi.fn();
    render(<Harness onSubmit={onSubmit} />);
    screen.getByRole("button", { name: "Locations" }).focus();
    await user.keyboard("{Enter}");
    const first = await screen.findByRole("menuitemcheckbox", { name: "Cabin" });
    await waitFor(() => expect(first).toHaveFocus());
    await user.keyboard("{Enter}");
    expect(first).toBeChecked();
    await user.keyboard("{ArrowDown}{Enter}");
    expect(screen.getByRole("menuitemcheckbox", { name: "Home" })).toBeChecked();
    expect(onSubmit).not.toHaveBeenCalled();
  });

  it("runs its action row and closes the list", async () => {
    const user = userEvent.setup();
    const onAction = vi.fn();
    render(<Harness onAction={onAction} />);
    await user.click(screen.getByRole("button", { name: "Locations" }));
    await user.click(await screen.findByRole("menuitem", { name: "New storage location…" }));
    expect(onAction).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByRole("menu")).not.toBeInTheDocument());
  });

  it("counts the choices when their names are too many for its one line", async () => {
    const user = userEvent.setup();
    const long = ["Safe deposit box", "Mother-in-law's garage", "Hunting camp up north"].map(
      (label, i) => ({ value: String(i), label }),
    );
    function Many() {
      const [values, setValues] = useState<string[]>([]);
      return (
        <MultiSelect
          label="Locations"
          noun="locations"
          values={values}
          onValuesChange={setValues}
          options={long}
        />
      );
    }
    render(<Many />);
    // Named before the list opens, which hides it from the accessibility tree.
    const trigger = screen.getByRole("button", { name: "Locations" });
    await user.click(trigger);
    await user.click(await screen.findByRole("menuitemcheckbox", { name: "Safe deposit box" }));
    expect(trigger).toHaveTextContent("Safe deposit box");
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Mother-in-law's garage" }));
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Hunting camp up north" }));
    expect(trigger).toHaveTextContent("3 locations");
  });

  it("says when there is nothing to choose", async () => {
    const user = userEvent.setup();
    render(
      <MultiSelect
        label="Locations"
        values={[]}
        onValuesChange={() => {}}
        options={[]}
        emptyText="No storage locations yet."
      />,
    );
    await user.click(screen.getByRole("button", { name: "Locations" }));
    expect(await screen.findByText("No storage locations yet.")).toBeInTheDocument();
  });
});
