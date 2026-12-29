"use client";

import { SignedOut } from "@/components/auth/signed-out";
import { Title } from "@/components/auth/title";
import { Field, PasswordField } from "@/components/ui/field";
import { Form, FormField, SubmitButton } from "@/components/ui/form";

export function SetupFlow({ site }) {
  const enter = () => {
    window.location.replace("/");
    return "leaving";
  };
  return (
    <SignedOut site={site} stop={5}>
      <Title text="You create the first owner. This page closes for good once that account exists.">
        Set up Rushwork
      </Title>
      <Form
        path="/setup"
        tooMany="tries from your network"
        explain={(error) => {
          if (error.code === "not_found") enter();
          if (error.code === "setup_code_invalid") {
            return "This setup code is not right, or its hour is over. Run the command again to get a new one.";
          }
        }}
        onDone={enter}
      >
        <FormField
          as={Field}
          label="Setup code"
          name="setup_code"
          spellCheck={false}
          autoCapitalize="characters"
          hint={
            <>
              Run <strong className="font-medium text-foreground">rushwork setup-code</strong> on your server to get it.
            </>
          }
        />
        <FormField as={Field} label="Name" name="name" autoComplete="name" />
        <FormField as={Field} label="Email" name="email" type="email" autoComplete="username" />
        <FormField as={PasswordField} label="Password" name="password" isNew />
        <SubmitButton working="Creating account...">Create owner account</SubmitButton>
      </Form>
    </SignedOut>
  );
}
