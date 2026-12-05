import * as React from 'react';
import { afterEach, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { Field } from '@base-ui/react/field';
import { Form } from '@base-ui/react/form';
afterEach(cleanup);

it('1: empty keyed controlled replacement retains filled', () => {
  function App() {
    const [swapped, swap] = React.useState(false);
    return <Field.Root data-testid="root">
      {swapped ? <Field.Control key="empty" value="" onValueChange={() => {}} /> : <Field.Control key="full" value="foo" onValueChange={() => {}} />}
      <button onClick={() => swap(true)}>swap</button>
    </Field.Root>;
  }
  render(<App />);
  expect(screen.getByTestId('root').hasAttribute('data-filled')).toBe(true);
  fireEvent.click(screen.getByRole('button'));
  expect((screen.getByRole('textbox') as HTMLInputElement).value).toBe('');
  expect(screen.getByTestId('root').hasAttribute('data-filled')).toBe(true);
});

it('2: prevented controlled echo validates and clears server error', () => {
  const validate = vi.fn(() => null);
  const changed = vi.fn();
  function App() {
    const [value, setValue] = React.useState('');
    return <Form errors={{ message: 'Server error' }}>
      <Field.Root name="message" validationMode="onChange" validate={validate}>
        <Field.Control value={value} onValueChange={(next) => { changed(next); setValue(next); }} />
        <Field.Error />
      </Field.Root>
    </Form>;
  }
  render(<App />);
  expect(screen.queryByText('Server error')).not.toBeNull();
  const control = screen.getByRole('textbox');
  control.addEventListener('input', (event) => event.preventDefault(), { capture: true, once: true });
  fireEvent.input(control, { cancelable: true, target: { value: 'a' } });
  expect(changed).toHaveBeenCalledTimes(1);
  expect(validate).toHaveBeenCalledTimes(1);
  expect(screen.queryByText('Server error')).toBeNull();
});

it('3: cancellation still marks metadata in current revision', () => {
  const validate = vi.fn(() => null);
  render(<Field.Root data-testid="root" validationMode="onChange" validate={validate}>
    <Field.Control onValueChange={(_, details) => details.cancel()} />
  </Field.Root>);
  fireEvent.change(screen.getByRole('textbox'), { target: { value: 'a' } });
  expect(validate).not.toHaveBeenCalled();
  expect(screen.getByTestId('root').hasAttribute('data-dirty')).toBe(true);
  expect(screen.getByTestId('root').hasAttribute('data-filled')).toBe(true);
});

it('2 stable errors: prevented controlled echo validates and clears server error', () => {
  const validate = vi.fn(() => null);
  const errors = { message: 'Server error' };
  function App() {
    const [value, setValue] = React.useState('');
    return <Form errors={errors}>
      <Field.Root name="message" validationMode="onChange" validate={validate}>
        <Field.Control value={value} onValueChange={setValue} />
        <Field.Error />
      </Field.Root>
    </Form>;
  }
  render(<App />);
  expect(screen.queryByText('Server error')).not.toBeNull();
  const control = screen.getByRole('textbox');
  control.addEventListener('input', (event) => event.preventDefault(), { capture: true, once: true });
  fireEvent.input(control, { cancelable: true, target: { value: 'a' } });
  expect(validate).toHaveBeenCalledTimes(1);
  expect(screen.queryByText('Server error')).toBeNull();
});
