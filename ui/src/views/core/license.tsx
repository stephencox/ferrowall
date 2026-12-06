// views/OPNsense/Core/license.volt: Lobby › License, the product's own name, website and
// copyright (from the box's version file, through the shell's facts), the BSD licence, and
// what OPNsense is based on. The volt's text isn't translated, nor is this.
import Box from "@mui/material/Box";
import Link from "@mui/material/Link";
import Typography from "@mui/material/Typography";
import { useEffect, useState } from "react";
import { call } from "../../api";
import type { ShellFacts } from "../../shell/types";

type Product = NonNullable<ShellFacts["product"]>;

export function CoreLicense() {
  const [product, setProduct] = useState<Product>();
  useEffect(() => {
    let alive = true;
    call<ShellFacts>("GET", "/ferrowall/shell").then(
      (facts) => {
        if (alive && facts.product) setProduct(facts.product);
      },
      () => undefined,
    );
    return () => {
      alive = false;
    };
  }, []);
  if (!product) return null;
  const name = product.name;
  return (
    <Box component="section" sx={{ "& p": { mb: 1.5 } }}>
      <Typography component="p">
        <Link href={product.website} target="_blank">
          {name}
          {name === "OPNsense" ? "®" : ""}
        </Link>{" "}
        is Copyright © {product.copyright_years} {product.copyright_owner}
        <br />
        All rights reserved.
      </Typography>
      <Typography component="p">
        Redistribution and use in source and binary forms, with or without
        modification, are permitted provided that the following conditions are
        met:
      </Typography>
      <ol>
        <li>
          Redistributions of source code must retain the above copyright notice,
          this list of conditions and the following disclaimer.
        </li>
        <li>
          Redistributions in binary form must reproduce the above copyright
          notice, this list of conditions and the following disclaimer in the
          documentation and/or other materials provided with the distribution.
        </li>
      </ol>
      <Typography component="p">
        THIS SOFTWARE IS PROVIDED &quot;AS IS&quot; AND ANY EXPRESS OR IMPLIED
        WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF
        MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN
        NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY DIRECT, INDIRECT,
        INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES (INCLUDING, BUT
        NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF
        USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON
        ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
        (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF
        THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
      </Typography>
      {name !== "OPNsense" && (
        <Typography component="p">
          {name} is based on{" "}
          <Link href="https://opnsense.org/" target="_blank">
            OPNsense®
          </Link>
          , copyright © Deciso B.V. All rights reserved.
        </Typography>
      )}
      <Typography component="p">
        OPNsense is based on{" "}
        <Link href="https://www.freebsd.org/" target="_blank">
          FreeBSD
        </Link>
        , copyright © The FreeBSD Project. All rights reserved.
      </Typography>
      <Typography component="p">
        OPNsense is a fork of{" "}
        <Link href="http://www.pfsense.org" target="_blank">
          pfSense®
        </Link>{" "}
        <small>
          (Copyright © 2004-2014 Electric Sheep Fencing, LLC. All rights
          reserved.)
        </small>
        , which is a fork of{" "}
        <Link href="http://m0n0.ch/wall" target="_blank">
          m0n0wall®
        </Link>{" "}
        <small>(Copyright © 2002-2013 Manuel Kasper)</small>.
      </Typography>
      <Typography component="p">
        OPNsense includes various freely available software packages and ports.
        The incorporated third party tools are listed{" "}
        <Link href="/ui/core/firmware#packages">here</Link>.
      </Typography>
      <Typography component="p">
        The authors of OPNsense would like to thank all contributors for their
        efforts.
      </Typography>
    </Box>
  );
}
